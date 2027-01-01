//! Passkeys (WebAuthn): logging in and confirming actions with a fingerprint.
//!
//! Their signatures are of P-256, which is not safe from quantum computers, so they
//! only guard this page on top of the login code. They are only ever checked here.

use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use kisi_chain::hex;
use kisi_core::{
    crypto::{Hash, tagged_hash},
    evm::verify_p256,
};
use serde::{Deserialize, Serialize};

use super::{auth, lock, page::sha256};
use crate::random;

/// Names the passkeys and the login code that they belong to.
const PASSKEY_FILE: &str = "dashboard-passkeys";
/// Under one name.
const MAX_PASSKEYS: usize = 10;
const CHALLENGE_LIFE: Duration = Duration::from_secs(2 * 60);
/// Of one session, so that it cannot push out those of another.
const MAX_CHALLENGES_OF_SESSION: usize = 8;
/// Of all sessions together.
const MAX_SESSION_CHALLENGES: usize = auth::MAX_SESSIONS * MAX_CHALLENGES_OF_SESSION;

/// The person was there, and was recognized.
const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
/// The data names a new key.
const ATTESTED: u8 = 0x40;

/// Why something is refused.
pub type Check<T> = Result<T, &'static str>;

/// What the browser sends to add a passkey. All but the name are base64url.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registration {
    pub client_data: String,
    pub authenticator_data: String,
    pub public_key: String,
}

/// What the browser sends when a passkey is used.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assertion {
    pub id: String,
    pub client_data: String,
    pub authenticator_data: String,
    pub signature: String,
}

/// What the data of a browser has to say.
pub struct Expected {
    pub challenge: Hash,
    /// Such as `http://localhost:5476` or `https://validator.example.com`.
    pub origin: String,
    /// The host name without port, which the passkey is bound to.
    pub name: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct NewKey {
    pub id: Vec<u8>,
    /// x then y.
    pub point: [u8; 64],
    pub counter: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientData {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
    #[serde(default)]
    cross_origin: bool,
}

fn client_data(encoded: &str) -> Check<(Vec<u8>, ClientData)> {
    let bytes = decode(encoded).ok_or("encoding")?;
    let data = serde_json::from_slice(&bytes).map_err(|_| "client data")?;
    Ok((bytes, data))
}

/// The challenge that the data answers, to look up what it was for.
pub fn challenge_of(encoded: &str) -> Check<Hash> {
    let (_, data) = client_data(encoded)?;
    let challenge = decode(&data.challenge).ok_or("challenge")?;
    challenge.try_into().map_err(|_| "challenge")
}

/// Returns the bytes, which are signed over.
fn check_client(encoded: &str, kind: &str, expected: &Expected) -> Check<Vec<u8>> {
    let (bytes, data) = client_data(encoded)?;
    if data.kind != kind {
        return Err("type");
    }
    if decode(&data.challenge).as_deref() != Some(&expected.challenge[..]) {
        return Err("challenge");
    }
    if data.origin != expected.origin {
        return Err("origin");
    }
    if data.cross_origin {
        return Err("cross origin");
    }
    Ok(bytes)
}

/// Returns the flags and the signature counter.
fn check_authenticator(data: &[u8], expected: &Expected) -> Check<(u8, u32)> {
    let (name, rest) = data.split_first_chunk::<32>().ok_or("authenticator data")?;
    if name[..] != sha256(expected.name.as_bytes()) {
        return Err("name");
    }
    let (&flags, rest) = rest.split_first().ok_or("authenticator data")?;
    if flags & USER_PRESENT == 0 {
        return Err("user presence");
    }
    if flags & USER_VERIFIED == 0 {
        return Err("user verification");
    }
    let counter = rest.first_chunk().ok_or("authenticator data")?;
    Ok((flags, u32::from_be_bytes(*counter)))
}

/// The id of the new key, after flags, counter and the model of the authenticator.
fn credential_id(data: &[u8]) -> Option<&[u8]> {
    let rest = data.get(32 + 1 + 4 + 16..)?;
    let (len, rest) = rest.split_first_chunk()?;
    let len = usize::from(u16::from_be_bytes(*len));
    rest.get(..len).filter(|id| (1..=1023).contains(&id.len()))
}

/// The point of a `SubjectPublicKeyInfo` of P-256, which has only one form. Nothing
/// else is accepted, so ES256 is the only algorithm.
fn point_of(info: &[u8]) -> Option<[u8; 64]> {
    const PREFIX: [u8; 27] = [
        0x30, 0x59, // all of it
        0x30, 0x13, // the algorithm:
        0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, // an elliptic curve key
        0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, // on P-256
        0x03, 0x42, 0x00, 0x04, // the point, not compressed
    ];
    info.strip_prefix(&PREFIX)?.try_into().ok()
}

/// A signature in DER, as r then s. Only the one right encoding is accepted.
fn parse_signature(der: &[u8]) -> Option<[u8; 64]> {
    // Two numbers of at most 33 bytes each, so lengths always fit in one byte
    let (&[tag, len], mut rest) = der.split_first_chunk()?;
    if tag != 0x30 || usize::from(len) != rest.len() || len > 70 {
        return None;
    }
    let mut signature = [0; 64];
    for half in signature.chunks_mut(32) {
        let (&[tag, len], after) = rest.split_first_chunk()?;
        if tag != 0x02 {
            return None;
        }
        let (number, after) = after.split_at_checked(usize::from(len))?;
        rest = after;
        let number = match number {
            // A zero in front keeps a number positive, and is only allowed for that
            [0, next, ..] if next & 0x80 != 0 => &number[1..],
            [0, _, ..] => return None,
            [first, ..] if first & 0x80 == 0 => number,
            _ => return None,
        };
        let start = 32usize.checked_sub(number.len())?;
        half[start..].copy_from_slice(number);
    }
    rest.is_empty().then_some(signature)
}

pub fn verify_registration(registration: &Registration, expected: &Expected) -> Check<NewKey> {
    check_client(&registration.client_data, "webauthn.create", expected)?;
    let data = decode(&registration.authenticator_data).ok_or("encoding")?;
    let (flags, counter) = check_authenticator(&data, expected)?;
    if flags & ATTESTED == 0 {
        return Err("no new key");
    }
    let id = credential_id(&data).ok_or("credential id")?.to_vec();
    let info = decode(&registration.public_key).ok_or("encoding")?;
    let point = point_of(&info).ok_or("algorithm")?;
    Ok(NewKey { id, point, counter })
}

/// Returns the new signature counter.
pub fn verify_assertion(
    assertion: &Assertion,
    expected: &Expected,
    point: &[u8; 64],
    stored: u32,
) -> Check<u32> {
    let client = check_client(&assertion.client_data, "webauthn.get", expected)?;
    let mut signed = decode(&assertion.authenticator_data).ok_or("encoding")?;
    let (_, counter) = check_authenticator(&signed, expected)?;
    // A counter that stands still or goes back tells of a copy of the key. Those
    // that never count stay at zero
    if (counter, stored) != (0, 0) && counter <= stored {
        return Err("counter");
    }
    signed.extend(sha256(&client));
    let der = decode(&assertion.signature).ok_or("encoding")?;
    let signature = parse_signature(&der).ok_or("signature encoding")?;
    let hash: Hash = sha256(&signed).try_into().map_err(|_| "hash")?;
    verify_p256(&hash, &signature, point)
        .then_some(counter)
        .ok_or("signature")
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64 for addresses, without padding.
pub fn encode(bytes: &[u8]) -> String {
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let mut three = [0; 3];
        three[..group.len()].copy_from_slice(group);
        let number = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for position in 0..=group.len() {
            let six = (number >> (18 - 6 * position)) % 64;
            text.push(char::from(LETTERS[six as usize]));
        }
    }
    text
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for letter in text.bytes() {
        let six = LETTERS.iter().position(|&l| l == letter)?;
        bits = (bits << 6 | six as u32) & 0xffff;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    // What is left over must be nothing but filling
    (count < 6 && bits & ((1 << count) - 1) == 0).then_some(bytes)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passkey {
    /// The host name that it was made for, and only works with.
    pub host: String,
    pub id: String,
    pub name: String,
    /// Unix time.
    pub added: u64,
    point: String,
    counter: u32,
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    /// The hash of the login code. Whoever saw an older code may have added a passkey,
    /// so those of another code do not count.
    code: String,
    keys: Vec<Passkey>,
}

/// The passkeys on disk.
pub struct Passkeys {
    dir: PathBuf,
    /// Held while reading and writing, so that nothing gets lost.
    turn: Mutex<()>,
}

impl Passkeys {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            turn: Mutex::default(),
        }
    }

    fn read(&self, code: &Hash) -> Stored {
        let text = fs::read(self.dir.join(PASSKEY_FILE)).ok();
        let stored: Option<Stored> = text.and_then(|text| serde_json::from_slice(&text).ok());
        let code = hex(code);
        let current = stored.filter(|stored| stored.code == code);
        current.unwrap_or(Stored {
            code,
            keys: Vec::new(),
        })
    }

    fn write(&self, stored: &Stored) -> Result<()> {
        let json = serde_json::to_string(stored).context("cannot write the passkeys")?;
        auth::write_private(&self.dir, PASSKEY_FILE, &json)
    }

    /// Those of one host name, for the current login code.
    pub fn list(&self, code: &Hash, host: &str) -> Vec<Passkey> {
        let _turn = lock(&self.turn);
        let mut keys = self.read(code).keys;
        keys.retain(|key| key.host == host);
        keys
    }

    pub fn add(
        &self,
        code: &Hash,
        host: &str,
        name: &str,
        key: &NewKey,
        now: u64,
    ) -> Result<Check<()>> {
        let _turn = lock(&self.turn);
        let mut stored = self.read(code);
        let id = encode(&key.id);
        let of_host = stored.keys.iter().filter(|k| k.host == host);
        if of_host.clone().any(|k| k.id == id) {
            return Ok(Err("This passkey was added before."));
        }
        if of_host.count() >= MAX_PASSKEYS {
            return Ok(Err("There are too many passkeys. Remove one first."));
        }
        stored.keys.push(Passkey {
            host: host.into(),
            id,
            name: name.into(),
            added: now,
            point: encode(&key.point),
            counter: key.counter,
        });
        self.write(&stored)?;
        Ok(Ok(()))
    }

    /// Whether there was such a passkey.
    pub fn remove(&self, code: &Hash, host: &str, id: &str) -> Result<bool> {
        let _turn = lock(&self.turn);
        let mut stored = self.read(code);
        let before = stored.keys.len();
        stored.keys.retain(|key| key.host != host || key.id != id);
        let removed = stored.keys.len() < before;
        self.write(&stored)?;
        Ok(removed)
    }

    /// Checks that one of the passkeys of this host has signed, and remembers its
    /// counter.
    pub fn check(&self, code: &Hash, assertion: &Assertion, expected: &Expected) -> Check<()> {
        let _turn = lock(&self.turn);
        let mut stored = self.read(code);
        let mut keys = stored.keys.iter_mut();
        let key = keys
            .find(|key| key.host == expected.name && key.id == assertion.id)
            .ok_or("unknown passkey")?;
        let point = decode(&key.point).and_then(|point| point.try_into().ok());
        let point = point.ok_or("damaged passkey")?;
        let counter = verify_assertion(assertion, expected, &point, key.counter)?;
        if counter != key.counter {
            key.counter = counter;
            // Without the new counter, a copy could pass later
            self.write(&stored).map_err(|error| {
                eprintln!("dashboard: {error:?}");
                "cannot store the counter"
            })?;
        }
        Ok(())
    }
}

/// What a challenge was asked for. The hashes are those of sessions and actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Login,
    Add {
        session: Hash,
    },
    Action {
        session: Hash,
        action: Hash,
    },
    /// Of the passkey with this id.
    Remove {
        session: Hash,
        id: Hash,
    },
}

impl Purpose {
    /// The session that has asked, or `None` before a login.
    fn session(self) -> Option<Hash> {
        match self {
            Self::Login => None,
            Self::Add { session } | Self::Action { session, .. } | Self::Remove { session, .. } => {
                Some(session)
            }
        }
    }
}

/// Names the passkey that is to be removed.
pub fn hash_of(id: &str) -> Hash {
    tagged_hash("KISI-v1/dashboard-passkey", &[id.as_bytes()])
}

struct Challenge {
    value: Hash,
    purpose: Purpose,
    host: String,
    made: Instant,
}

/// Challenges that wait to be signed, in memory only.
pub struct Challenges {
    waiting: Mutex<Vec<Challenge>>,
    /// Marks those for a login as made here. Anybody can ask for them, so remembering each
    /// one would let strangers push out the one of the operator.
    key: Hash,
    since: Instant,
    /// Those for a login that were used, and when.
    used: Mutex<Vec<(Hash, Instant)>>,
}

impl Default for Challenges {
    fn default() -> Self {
        Self {
            waiting: Mutex::default(),
            key: random(),
            since: Instant::now(),
            used: Mutex::default(),
        }
    }
}

impl Challenges {
    /// Of a login: the time, a random number, and the proof that both are from here.
    fn login_challenge(&self, first: &[u8; 16], host: &str) -> Hash {
        let parts: [&[u8]; 3] = [&self.key, first, host.as_bytes()];
        let mut value = tagged_hash("KISI-v1/dashboard-login", &parts);
        value[..16].copy_from_slice(first);
        value
    }

    /// Whether `value` was made here for a login not long ago, and was not used yet.
    fn take_login(&self, value: &Hash, host: &str, now: Instant) -> bool {
        let first: &[u8; 16] = value.first_chunk().expect("it is longer");
        if !auth::is_same(&self.login_challenge(first, host), value) {
            return false;
        }
        let made = u32::from_be_bytes(*value.first_chunk().expect("it is longer"));
        let made = self.since + Duration::from_secs(made.into());
        if now.saturating_duration_since(made) >= CHALLENGE_LIFE {
            return false;
        }
        !lock(&self.used).iter().any(|(known, _)| known == value)
    }

    /// Has to be called once a login has worked, so that its signature does not work again.
    pub fn use_up(&self, value: &Hash, now: Instant) {
        let mut used = lock(&self.used);
        used.retain(|(_, at)| now.saturating_duration_since(*at) < CHALLENGE_LIFE);
        used.push((*value, now));
    }

    pub fn make(&self, purpose: Purpose, host: &str, now: Instant) -> Hash {
        if purpose == Purpose::Login {
            let mut first: [u8; 16] = random();
            let seconds = now.saturating_duration_since(self.since).as_secs();
            let seconds = u32::try_from(seconds).unwrap_or(u32::MAX);
            first[..4].copy_from_slice(&seconds.to_be_bytes());
            return self.login_challenge(&first, host);
        }
        let value = random();
        self.keep(value, purpose, host, now);
        value
    }

    /// Apart from [`Self::make`] only for tests, which have recorded signatures.
    pub fn keep(&self, value: Hash, purpose: Purpose, host: &str, now: Instant) {
        let mut all = lock(&self.waiting);
        all.retain(|c| now.duration_since(c.made) < CHALLENGE_LIFE);
        // The oldest of the same asker goes, if it has as many as it may
        let asker = purpose.session();
        let of_asker = |c: &Challenge| c.purpose.session() == asker;
        if all.iter().filter(|c| of_asker(c)).count() >= MAX_CHALLENGES_OF_SESSION {
            if let Some(oldest) = all.iter().position(of_asker) {
                all.remove(oldest);
            }
        } else if asker.is_some() {
            let of_sessions = |c: &Challenge| c.purpose.session().is_some();
            if all.iter().filter(|c| of_sessions(c)).count() >= MAX_SESSION_CHALLENGES
                && let Some(oldest) = all.iter().position(of_sessions)
            {
                all.remove(oldest);
            }
        }
        all.push(Challenge {
            value,
            purpose,
            host: host.into(),
            made: now,
        });
    }

    /// Tests give the same recorded value more than once.
    #[cfg(test)]
    pub fn forget_all(&self) {
        lock(&self.waiting).clear();
    }

    /// Whether `value` was made for exactly this. It is gone afterwards either way, but one for
    /// a login only after [`Self::use_up`].
    pub fn take(&self, value: &Hash, purpose: Purpose, host: &str, now: Instant) -> bool {
        let mut all = lock(&self.waiting);
        let Some(position) = all.iter().position(|c| c.value == *value) else {
            drop(all);
            return purpose == Purpose::Login && self.take_login(value, host, now);
        };
        let found = all.remove(position);
        found.purpose == purpose
            && found.host == host
            && now.duration_since(found.made) < CHALLENGE_LIFE
    }
}

/// Recorded from the virtual authenticator of Chromium on the page of a running node
/// at `http://localhost:5476`, since nothing here may sign with P-256. The counter
/// was 1 at the registration, 2 at the login and 3 at the action, which was `stop`.
#[cfg(test)]
pub(super) mod vectors {
    pub const ORIGIN: &str = "http://localhost:5476";
    pub const ID: &str = "2vXIixv9INTzd3yPMJwtj-0NcvwM4_C7iXSuJE_mekw";
    pub const REGISTRATION_CHALLENGE: &str = "_dn3YGqhGpcFTku9uUJPhW2jr1aiVV06bOCgvUQHvuw";
    pub const REGISTRATION_CLIENT: &str = "eyJ0eXBlIjoid2ViYXV0aG4uY3JlYXRlIiwiY2hhbGxlbmdlIjoiX2RuM1lHcWhHcGNGVGt1OXVVSlBoVzJqcjFhaVZWMDZiT0NndlVRSHZ1dyIsIm9yaWdpbiI6Imh0dHA6Ly9sb2NhbGhvc3Q6NTQ3NiIsImNyb3NzT3JpZ2luIjpmYWxzZX0";
    pub const REGISTRATION_DATA: &str = "SZYN5YgOjGh0NBcPZHZgW4_krrmihjLHmVzzuoMdl2NFAAAAAQECAwQFBgcIAQIDBAUGBwgAINr1yIsb_SDU83d8jzCcLY_tDXL8DOPwu4l0riRP5npMpQECAyYgASFYIGlxB18jlWHS6lBFsZeVyOPolSYJOTiABQkF4PGgRHjQIlggA-skqYcXiD_0IvPytCDM5hKyrNijC4AQQMB3lEiEq94";
    pub const PUBLIC_KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEaXEHXyOVYdLqUEWxl5XI4-iVJgk5OIAFCQXg8aBEeNAD6ySphxeIP_Qi8_K0IMzmErKs2KMLgBBAwHeUSISr3g";
    pub const LOGIN_CHALLENGE: &str = "qXS0mSRkk6lrEKgh_vlSx7HczkkWbnzEaNqr-xyQZkY";
    pub const LOGIN_CLIENT: &str = "eyJ0eXBlIjoid2ViYXV0aG4uZ2V0IiwiY2hhbGxlbmdlIjoicVhTMG1TUmtrNmxyRUtnaF92bFN4N0hjemtrV2JuekVhTnFyLXh5UVprWSIsIm9yaWdpbiI6Imh0dHA6Ly9sb2NhbGhvc3Q6NTQ3NiIsImNyb3NzT3JpZ2luIjpmYWxzZX0";
    pub const LOGIN_DATA: &str = "SZYN5YgOjGh0NBcPZHZgW4_krrmihjLHmVzzuoMdl2MFAAAAAg";
    pub const LOGIN_SIGNATURE: &str = "MEUCIQC5csBh7jnfvsrWxRkoOKZ91skOWZoY1lNDG0778JXhYgIgWyHt1E_YrHAnuHEi1iPSxZA9q8YPJufUe6aFmaysPxE";
    pub const ACTION_CHALLENGE: &str = "hHMrA2t7DP52R9Z0d6ktG-jNCXeS1yOl4MelB041bmY";
    pub const ACTION_CLIENT: &str = "eyJ0eXBlIjoid2ViYXV0aG4uZ2V0IiwiY2hhbGxlbmdlIjoiaEhNckEydDdEUDUyUjlaMGQ2a3RHLWpOQ1hlUzF5T2w0TWVsQjA0MWJtWSIsIm9yaWdpbiI6Imh0dHA6Ly9sb2NhbGhvc3Q6NTQ3NiIsImNyb3NzT3JpZ2luIjpmYWxzZSwib3RoZXJfa2V5c19jYW5fYmVfYWRkZWRfaGVyZSI6ImRvIG5vdCBjb21wYXJlIGNsaWVudERhdGFKU09OIGFnYWluc3QgYSB0ZW1wbGF0ZS4gU2VlIGh0dHBzOi8vZ29vLmdsL3lhYlBleCJ9";
    pub const ACTION_DATA: &str = "SZYN5YgOjGh0NBcPZHZgW4_krrmihjLHmVzzuoMdl2MFAAAAAw";
    pub const ACTION_SIGNATURE: &str = "MEUCIQDrKypkQNQWgU6Kz8tx8b4qMQLV6y6wnQsT3vAonNEkrAIgJZSnWvTi5phKOa4EL6hoNnXCLmBpzjSBnbXl-KzbDmw";

    use super::{Assertion, Registration, decode};

    pub fn challenge(text: &str) -> [u8; 32] {
        decode(text).unwrap().try_into().unwrap()
    }

    pub fn registration() -> Registration {
        Registration {
            client_data: REGISTRATION_CLIENT.into(),
            authenticator_data: REGISTRATION_DATA.into(),
            public_key: PUBLIC_KEY.into(),
        }
    }

    pub fn login() -> Assertion {
        Assertion {
            id: ID.into(),
            client_data: LOGIN_CLIENT.into(),
            authenticator_data: LOGIN_DATA.into(),
            signature: LOGIN_SIGNATURE.into(),
        }
    }

    pub fn action() -> Assertion {
        Assertion {
            id: ID.into(),
            client_data: ACTION_CLIENT.into(),
            authenticator_data: ACTION_DATA.into(),
            signature: ACTION_SIGNATURE.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{vectors::*, *};

    fn expected(value: &str) -> Expected {
        Expected {
            challenge: challenge(value),
            origin: ORIGIN.into(),
            name: "localhost".into(),
        }
    }

    fn key() -> NewKey {
        let expected = expected(REGISTRATION_CHALLENGE);
        verify_registration(&registration(), &expected).unwrap()
    }

    /// Changes the bytes behind base64url.
    fn changed(encoded: &str, change: impl FnOnce(&mut Vec<u8>)) -> String {
        let mut bytes = decode(encoded).unwrap();
        change(&mut bytes);
        encode(&bytes)
    }

    fn replaced(encoded: &str, from: &str, to: &str) -> String {
        changed(encoded, |bytes| {
            let text = String::from_utf8(bytes.clone()).unwrap();
            assert!(text.contains(from), "{text}");
            *bytes = text.replace(from, to).into_bytes();
        })
    }

    #[test]
    fn a_registration_of_a_browser_is_accepted() {
        let key = key();
        assert_eq!(encode(&key.id), ID);
        assert_eq!(key.counter, 1);
    }

    /// Without a signature, each check is all that stands in the way.
    #[test]
    fn every_part_of_a_registration_is_checked() {
        let refused = |change: &dyn Fn(&mut Registration, &mut Expected)| {
            let mut registration = registration();
            let mut expected = expected(REGISTRATION_CHALLENGE);
            change(&mut registration, &mut expected);
            verify_registration(&registration, &expected).unwrap_err()
        };
        let client = |from: &'static str, to: &'static str| {
            move |r: &mut Registration, _: &mut Expected| {
                r.client_data = replaced(&r.client_data, from, to);
            }
        };
        let create = client("webauthn.create", "webauthn.get");
        assert_eq!(refused(&create), "type");
        let cross = client("\"crossOrigin\":false", "\"crossOrigin\":true");
        assert_eq!(refused(&cross), "cross origin");
        assert_eq!(refused(&|_, e| e.challenge[0] ^= 1), "challenge");
        for origin in ["http://localhost:5477", "https://localhost:5476"] {
            let other = |_: &mut Registration, e: &mut Expected| e.origin = origin.into();
            assert_eq!(refused(&other), "origin");
        }
        assert_eq!(refused(&|_, e| e.name = "example.com".into()), "name");
        let flags = |clear: u8| {
            move |r: &mut Registration, _: &mut Expected| {
                r.authenticator_data = changed(&r.authenticator_data, |d| d[32] &= !clear);
            }
        };
        assert_eq!(refused(&flags(USER_PRESENT)), "user presence");
        assert_eq!(refused(&flags(USER_VERIFIED)), "user verification");
        assert_eq!(refused(&flags(ATTESTED)), "no new key");
        let no_id = |r: &mut Registration, _: &mut Expected| {
            r.authenticator_data = changed(&r.authenticator_data, |d| d.truncate(55));
        };
        assert_eq!(refused(&no_id), "credential id");
        let empty_id = |r: &mut Registration, _: &mut Expected| {
            r.authenticator_data = changed(&r.authenticator_data, |d| d[53..55].fill(0));
        };
        assert_eq!(refused(&empty_id), "credential id");
        // Another curve, such as one of RSA or Ed25519 would be
        let other = |r: &mut Registration, _: &mut Expected| {
            r.public_key = changed(&r.public_key, |key| key[22] ^= 1);
        };
        assert_eq!(refused(&other), "algorithm");
    }

    #[test]
    fn signatures_of_a_browser_are_accepted() {
        let point = key().point;
        let login = verify_assertion(&login(), &expected(LOGIN_CHALLENGE), &point, 1);
        assert_eq!(login, Ok(2));
        let action = verify_assertion(&action(), &expected(ACTION_CHALLENGE), &point, 2);
        assert_eq!(action, Ok(3));
    }

    #[test]
    fn every_part_of_an_assertion_is_checked() {
        let point = key().point;
        let refused = |change: &dyn Fn(&mut Assertion, &mut Expected, &mut u32)| {
            let mut assertion = login();
            let mut expected = expected(LOGIN_CHALLENGE);
            let mut stored = 1;
            change(&mut assertion, &mut expected, &mut stored);
            verify_assertion(&assertion, &expected, &point, stored).unwrap_err()
        };
        // These leave the signature whole, so only their check is in the way
        assert_eq!(refused(&|_, e, _| e.challenge[31] ^= 1), "challenge");
        assert_eq!(refused(&|_, e, _| e.origin.push('0')), "origin");
        assert_eq!(refused(&|_, e, _| e.name = "example.com".into()), "name");
        for stored in [2, 3, u32::MAX] {
            assert_eq!(refused(&|_, _, s| *s = stored), "counter");
        }
        // These break the signature too, so the reason shows which check came first
        let client = |from: &'static str, to: &'static str| {
            move |a: &mut Assertion, _: &mut Expected, _: &mut u32| {
                a.client_data = replaced(&a.client_data, from, to);
            }
        };
        assert_eq!(refused(&client("webauthn.get", "webauthn.create")), "type");
        let cross = client("\"crossOrigin\":false", "\"crossOrigin\":true");
        assert_eq!(refused(&cross), "cross origin");
        let data = |change: fn(&mut Vec<u8>)| {
            move |a: &mut Assertion, _: &mut Expected, _: &mut u32| {
                a.authenticator_data = changed(&a.authenticator_data, change);
            }
        };
        assert_eq!(refused(&data(|d| d[32] &= !USER_PRESENT)), "user presence");
        let unverified = data(|d| d[32] &= !USER_VERIFIED);
        assert_eq!(refused(&unverified), "user verification");
        // Both sides signed: what the browser says, and what the authenticator says
        assert_eq!(refused(&data(|d| d[36] += 1)), "signature");
        let spaced = client("\"crossOrigin\":false", "\"crossOrigin\": false");
        assert_eq!(refused(&spaced), "signature");
        let other = |a: &mut Assertion, _: &mut Expected, _: &mut u32| {
            a.signature = ACTION_SIGNATURE.into();
        };
        assert_eq!(refused(&other), "signature");
        let mut wrong = point;
        wrong[0] ^= 1;
        let result = verify_assertion(&login(), &expected(LOGIN_CHALLENGE), &wrong, 1);
        assert_eq!(result, Err("signature"));
    }

    #[test]
    fn only_the_one_encoding_of_a_signature_is_read() {
        let integer = |bytes: &[u8]| [&[0x02, bytes.len() as u8], bytes].concat();
        let sequence = |r: &[u8], s: &[u8]| {
            let body = [integer(r), integer(s)].concat();
            [vec![0x30, body.len() as u8], body].concat()
        };
        let mut both = [0; 64];
        (both[31], both[32], both[63]) = (1, 0x80, 2);
        let mut large = [0; 32];
        (large[0], large[31]) = (0x80, 2);
        let padded = [&[0][..], &large].concat();
        let good = sequence(&[1], &padded);
        assert_eq!(parse_signature(&good), Some(both));
        for wrong in [
            sequence(&[0, 1], &[1]),
            sequence(&[0x80], &[1]),
            sequence(&[], &[1]),
            sequence(&[1; 33], &[1]),
            [good.clone(), vec![0]].concat(),
            good[..good.len() - 1].to_vec(),
            [&[0x31][..], &good[1..]].concat(),
            [&[0x30, 0x81][..], &good[1..]].concat(),
        ] {
            assert_eq!(parse_signature(&wrong), None, "{wrong:02x?}");
        }
        // Three numbers
        let three = [integer(&[1]), integer(&[1]), integer(&[1])].concat();
        let three = [vec![0x30, three.len() as u8], three].concat();
        assert_eq!(parse_signature(&three), None);
    }

    #[test]
    fn base64url_is_read_strictly() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", b"\xfb\xff\xfe\x00"] {
            assert_eq!(decode(&encode(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(encode(b"\xfb\xff"), "-_8");
        for wrong in ["A", "AB", "-_9", "ab=", "a+b/", "a b"] {
            assert_eq!(decode(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_challenge_is_for_one_thing_once_and_not_for_long() {
        let all = Challenges::default();
        let start = Instant::now();
        let add = Purpose::Add { session: [1; 32] };
        let make = || all.make(add, "localhost", start);
        let value = make();
        assert!(all.take(&value, add, "localhost", start));
        assert!(!all.take(&value, add, "localhost", start), "used once");
        for purpose in [Purpose::Login, Purpose::Add { session: [2; 32] }] {
            assert!(!all.take(&make(), purpose, "localhost", start));
        }
        let action = |action| Purpose::Action {
            session: [1; 32],
            action,
        };
        let value = all.make(action([3; 32]), "localhost", start);
        assert!(!all.take(&value, action([4; 32]), "localhost", start));
        assert!(!all.take(&make(), add, "example.com", start));
        let soon = start + CHALLENGE_LIFE - Duration::from_secs(1);
        assert!(all.take(&make(), add, "localhost", soon));
        assert!(!all.take(&make(), add, "localhost", start + CHALLENGE_LIFE));
        assert_ne!(make(), make());
    }

    #[test]
    fn challenges_are_limited_for_each_asker_alone() {
        let all = Challenges::default();
        let start = Instant::now();
        let make = |purpose| all.make(purpose, "localhost", start);
        let take = |value, purpose| all.take(value, purpose, "localhost", start);
        let one = Purpose::Add { session: [1; 32] };
        let two = Purpose::Remove {
            session: [2; 32],
            id: [0; 32],
        };
        let other = make(two);
        let login = make(Purpose::Login);
        let (first, second) = (make(one), make(one));
        (2..=MAX_CHALLENGES_OF_SESSION).for_each(|_| _ = make(one));
        assert!(!take(&first, one), "the oldest of its own went");
        assert!(take(&second, one));
        assert!(take(&other, two), "not one of another session");
        assert!(take(&login, Purpose::Login), "not one for logging in");

        // Strangers can ask for as many as they like
        let login = make(Purpose::Login);
        let other = make(two);
        (0..1_000).for_each(|_| _ = make(Purpose::Login));
        assert!(take(&login, Purpose::Login));
        assert!(take(&other, two), "not one of a session");
    }

    #[test]
    fn a_challenge_for_a_login_works_once_and_not_for_long() {
        let all = Challenges::default();
        let start = Instant::now();
        let take = |value: &Hash, host: &str, at| all.take(value, Purpose::Login, host, at);
        let value = all.make(Purpose::Login, "localhost", start);
        for place in [0, 15, 16, 31] {
            let mut other = value;
            other[place] ^= 1;
            assert!(!take(&other, "localhost", start), "{place}");
        }
        assert!(!take(&value, "example.com", start));
        assert!(!Challenges::default().take(&value, Purpose::Login, "localhost", start));
        assert!(!all.take(
            &value,
            Purpose::Add { session: [1; 32] },
            "localhost",
            start
        ));
        let soon = start + CHALLENGE_LIFE - Duration::from_secs(1);
        assert!(take(&value, "localhost", soon));
        assert!(!take(&value, "localhost", start + CHALLENGE_LIFE));
        all.use_up(&value, soon);
        assert!(!take(&value, "localhost", soon));
    }

    #[test]
    fn challenges_of_many_sessions_are_limited_together() {
        let all = Challenges::default();
        let start = Instant::now();
        for session in 0..=u8::MAX {
            let add = Purpose::Add {
                session: [session; 32],
            };
            all.make(add, "localhost", start);
        }
        assert_eq!(lock(&all.waiting).len(), MAX_SESSION_CHALLENGES);
        // Those whose time has passed make room
        let add = Purpose::Add { session: [1; 32] };
        all.make(add, "localhost", start + CHALLENGE_LIFE);
        assert_eq!(lock(&all.waiting).len(), 1);
    }

    #[test]
    fn a_passkey_only_works_under_its_own_name() {
        let dir = tempfile::tempdir().unwrap();
        let passkeys = Passkeys::new(dir.path().into());
        let code = [1; 32];
        let expected = expected(LOGIN_CHALLENGE);
        let add = |host| passkeys.add(&code, host, "a", &key(), 5).unwrap().unwrap();
        add("example.com");
        let result = passkeys.check(&code, &login(), &expected);
        assert_eq!(result, Err("unknown passkey"));
        add("localhost");
        assert_eq!(passkeys.check(&code, &login(), &expected), Ok(()));
    }

    #[test]
    fn passkeys_are_stored_for_one_code_and_limited() {
        let dir = tempfile::tempdir().unwrap();
        let passkeys = Passkeys::new(dir.path().into());
        let (code, other) = ([1; 32], [2; 32]);
        let numbered = |number: u8| NewKey {
            id: vec![number],
            ..key()
        };
        let add = |code: &Hash, host: &str, number| {
            let added = passkeys.add(code, host, "a", &numbered(number), 5);
            added.unwrap()
        };
        for number in 0..MAX_PASSKEYS as u8 {
            assert_eq!(add(&code, "localhost", number), Ok(()));
        }
        assert!(
            add(&code, "localhost", 100)
                .unwrap_err()
                .contains("too many")
        );
        assert!(add(&code, "localhost", 0).unwrap_err().contains("before"));
        assert_eq!(add(&code, "example.com", 100), Ok(()));
        assert_eq!(passkeys.list(&code, "localhost").len(), MAX_PASSKEYS);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let meta = fs::metadata(dir.path().join(PASSKEY_FILE)).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        }
        passkeys
            .remove(&code, "example.com", &encode(&[0]))
            .unwrap();
        assert_eq!(passkeys.list(&code, "localhost").len(), MAX_PASSKEYS);
        passkeys.remove(&code, "localhost", &encode(&[0])).unwrap();
        assert_eq!(passkeys.list(&code, "localhost").len(), MAX_PASSKEYS - 1);
        // A new login code
        assert_eq!(passkeys.list(&other, "localhost"), []);
        assert_eq!(add(&other, "localhost", 1), Ok(()));
        assert_eq!(passkeys.list(&code, "localhost"), []);
    }
}
