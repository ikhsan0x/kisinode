//! Who may use the dashboard: login codes, sessions and the names it answers to.

use std::{
    collections::VecDeque,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use axum::http::{HeaderMap, header};
use kisi_chain::{hex, unhex};
use kisi_core::crypto::{Hash, tagged_hash};

use super::lock;
use crate::random;

/// Holds the hash of the login code.
const CODE_FILE: &str = "dashboard-code";
/// The public name under which the dashboard can be reached, if it has one.
const HOST_FILE: &str = "dashboard-host";
/// There while the operator wants the validator to stop.
const STOPPED_FILE: &str = "validator-stopped";

const COOKIE: &str = "kisi_session";
/// Browsers send a cookie of localhost to every program on this machine, whatever its port
/// is. So the page also has to send this, which it keeps where only its own port can read it.
pub(super) const PAGE_HEADER: &str = "x-kisi-page";
const SESSION_LIFE: Duration = Duration::from_secs(12 * 60 * 60);
pub(super) const MAX_SESSIONS: usize = 16;
/// Wrong codes and passkeys of everybody together, since a proxy hides who is who. The right
/// one always counts, or strangers could lock the operator out. Nobody can guess 130 bits.
const MAX_WRONG: usize = 5;
const WRONG_WINDOW: Duration = Duration::from_secs(60);
/// Crockford's base32, which leaves out i, l, o and u.
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// Makes a new login code and stores its hash in `dir`. The code itself is nowhere
/// but in the answer. Sessions that were opened with an older one end.
pub fn make_code(dir: &Path) -> Result<String> {
    let number = u128::from_le_bytes(random());
    let letters = (0..26).rev().map(|at| {
        let five = (number >> (5 * at)) as usize % 32;
        char::from(ALPHABET[five])
    });
    let letters: Vec<char> = letters.collect();
    let groups = letters.chunks(4).map(|group| group.iter().collect());
    let code = groups.collect::<Vec<String>>().join("-");
    write_private(dir, CODE_FILE, &hex(&code_hash(&code)))?;
    Ok(code)
}

/// Sets or removes the public name of the dashboard.
pub fn write_host(dir: &Path, name: Option<&str>) -> Result<()> {
    let Some(name) = name else {
        return remove(dir, HOST_FILE);
    };
    let name = name.to_ascii_lowercase();
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    ensure!(
        !name.is_empty() && name.len() <= 253 && name.chars().all(is_name),
        "{name} is not the name of a host, such as validator.example.com"
    );
    write_private(dir, HOST_FILE, &name)
}

/// Whether the operator has stopped the validator, which restarts must not undo.
pub fn wants_to_stop(dir: &Path) -> bool {
    dir.join(STOPPED_FILE).exists()
}

pub fn set_stop_wish(dir: &Path, stop: bool) -> Result<()> {
    if stop {
        write_private(dir, STOPPED_FILE, "stopped")
    } else {
        remove(dir, STOPPED_FILE)
    }
}

pub(super) fn has_code(dir: &Path) -> bool {
    stored_code(dir).is_some()
}

fn remove(dir: &Path, name: &str) -> Result<()> {
    let path = dir.join(name);
    match fs::remove_file(&path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Replaces the file in one step, readable by its owner only.
pub(super) fn write_private(dir: &Path, name: &str, content: &str) -> Result<()> {
    let path = dir.join(name);
    let temporary = dir.join(format!(".{name}.{}", hex(&random::<8>())));
    let write = || -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temporary)?;
        // So that root can make a code for the user that runs the node. Others may
        // not do this, and do not need it
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, fchown};
            let owner = fs::metadata(dir)?;
            let _ = fchown(&file, Some(owner.uid()), Some(owner.gid()));
        }
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, &path)
    };
    write()
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })
        .with_context(|| format!("cannot write {}", path.display()))
}

/// Case, spaces and hyphens do not matter, so that typing it is forgiving.
pub(super) fn code_hash(code: &str) -> Hash {
    let kept = code.chars().filter(|c| !c.is_whitespace() && *c != '-');
    let kept = kept.collect::<String>().to_ascii_lowercase();
    tagged_hash("KISI-v1/dashboard-code", &[kept.as_bytes()])
}

pub(super) fn stored_code(dir: &Path) -> Option<Hash> {
    unhex(fs::read_to_string(dir.join(CODE_FILE)).ok()?.trim())
}

/// Takes the same time wherever the first difference is.
pub(super) fn is_same(a: &Hash, b: &Hash) -> bool {
    let difference = a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b));
    std::hint::black_box(difference) == 0
}

fn session_hash(token: &str) -> Hash {
    tagged_hash("KISI-v1/dashboard-session", &[token.as_bytes()])
}

/// Which of the names that the dashboard answers to a request has used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Host {
    /// This machine itself, also through an SSH tunnel.
    Local,
    Public,
}

/// The name under which a request came, from its `Host` header.
pub(super) struct Named<'a> {
    /// The header, port and all.
    pub host: &'a str,
    /// Without the port, in lower case.
    pub name: String,
    pub kind: Host,
}

impl Named<'_> {
    /// The origin that a browser reports for the page at this name.
    pub fn origin(&self) -> String {
        match self.kind {
            Host::Local => format!("http://{}", self.host),
            // Without a port, since it is the one of HTTPS
            Host::Public => format!("https://{}", self.name),
        }
    }

    /// Passkeys are bound to a name, and an address is none.
    pub fn takes_passkeys(&self) -> bool {
        self.name != "127.0.0.1" && self.name != "[::1]"
    }
}

/// `None` for a name that is not ours.
pub(super) fn host_of<'a>(headers: &'a HeaderMap, dir: &Path) -> Option<Named<'a>> {
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = hosts.next()?.to_str().ok()?;
    if hosts.next().is_some() {
        return None;
    }
    let name = without_port(host)?.to_ascii_lowercase();
    if ["localhost", "127.0.0.1", "[::1]"].contains(&name.as_str()) {
        let kind = Host::Local;
        return Some(Named { host, name, kind });
    }
    let public = fs::read_to_string(dir.join(HOST_FILE)).ok()?;
    let kind = Host::Public;
    (name == public.trim().to_ascii_lowercase()).then_some(Named { host, name, kind })
}

fn without_port(host: &str) -> Option<&str> {
    // The colons of an IPv6 address are not the one before the port
    let end = match host.starts_with('[') {
        true => host.find(']')? + 1,
        false => host.find(':').unwrap_or(host.len()),
    };
    let (name, rest) = host.split_at(end);
    let is_port = |port: &str| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit());
    (rest.is_empty() || rest.strip_prefix(':').is_some_and(is_port)).then_some(name)
}

/// Whether the page that sends this request came from the same address.
pub(super) fn is_same_origin(headers: &HeaderMap, host: &str) -> bool {
    let origin = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok());
    let from = origin.and_then(|origin| {
        let http = origin.strip_prefix("http://");
        http.or_else(|| origin.strip_prefix("https://"))
    });
    from.is_some_and(|from| from.eq_ignore_ascii_case(host))
}

/// Scripts cannot read it, and no other website can send it along. Over the public
/// name it only travels encrypted. SSH tunnels speak plain HTTP.
pub(super) fn cookie(token: &str, public: bool) -> String {
    let secure = if public { "; Secure" } else { "" };
    format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/{secure}")
}

fn tokens(headers: &HeaderMap) -> impl Iterator<Item = &str> {
    let cookies = headers.get_all(header::COOKIE).iter();
    let cookies = cookies.filter_map(|value| value.to_str().ok());
    cookies
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

/// Why a proof of who somebody is does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Denied {
    Wrong,
    TooMany,
}

struct Session {
    token: Hash,
    /// The hash of the code that was current when it was opened.
    code: Hash,
    /// The name it was opened under. It does not work under another, or a stolen one
    /// could go where no passkey asks for a confirmation.
    name: String,
    opened: Instant,
}

#[derive(Default)]
struct Memory {
    sessions: Vec<Session>,
    wrong: VecDeque<Instant>,
}

/// Sessions live in memory only, so a restart ends them all.
pub(super) struct Auth {
    dir: PathBuf,
    /// Makes what the page sends besides its cookie.
    key: Hash,
    memory: Mutex<Memory>,
}

impl Auth {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            key: random(),
            memory: Mutex::default(),
        }
    }

    /// Checks a code or a passkey. `check` gets the hash of the current code.
    pub fn attempt<T>(
        &self,
        now: Instant,
        check: impl FnOnce(&Hash) -> Option<T>,
    ) -> Result<T, Denied> {
        let mut memory = lock(&self.memory);
        let is_old = |at: &Instant| now.duration_since(*at) >= WRONG_WINDOW;
        while memory.wrong.front().is_some_and(is_old) {
            memory.wrong.pop_front();
        }
        // Read every time, so that a new code needs no restart
        let right = stored_code(&self.dir).and_then(|code| check(&code));
        right.ok_or_else(|| {
            if memory.wrong.len() >= MAX_WRONG {
                return Denied::TooMany;
            }
            memory.wrong.push_back(now);
            Denied::Wrong
        })
    }

    /// Returns the hash of the code that was right. There can be a new one at any moment.
    pub fn check_code(&self, typed: &str, now: Instant) -> Result<Hash, Denied> {
        let typed = code_hash(typed);
        self.attempt(now, |code| is_same(code, &typed).then_some(*code))
    }

    /// What the page has to send in [`PAGE_HEADER`], for the token of its session.
    pub fn page_secret(&self, token: &str) -> String {
        let parts: [&[u8]; 2] = [&self.key, token.as_bytes()];
        hex(&tagged_hash("KISI-v1/dashboard-page", &parts))
    }

    /// Opens a session for somebody who has passed [`Self::attempt`] with `code`, and
    /// returns its token.
    pub fn open_session(&self, code: Hash, name: &str, now: Instant) -> String {
        let token = hex(&random::<16>());
        let mut memory = lock(&self.memory);
        if memory.sessions.len() >= MAX_SESSIONS {
            memory.sessions.remove(0);
        }
        memory.sessions.push(Session {
            token: session_hash(&token),
            code,
            name: name.into(),
            opened: now,
        });
        token
    }

    /// The hash of the open session of a request.
    pub fn session(&self, headers: &HeaderMap, name: &str, now: Instant) -> Option<Hash> {
        let code = stored_code(&self.dir)?;
        let mut memory = lock(&self.memory);
        memory.sessions.retain(|session| {
            session.code == code && now.duration_since(session.opened) < SESSION_LIFE
        });
        let mut pages = headers.get_all(PAGE_HEADER).iter();
        let page = session_hash(pages.next()?.to_str().ok()?);
        tokens(headers).find_map(|token| {
            if !is_same(&session_hash(&self.page_secret(token)), &page) {
                return None;
            }
            let hash = session_hash(token);
            let mut sessions = memory.sessions.iter();
            let found = sessions.any(|s| is_same(&s.token, &hash) && s.name == name);
            found.then_some(hash)
        })
    }

    pub fn logout(&self, headers: &HeaderMap) {
        let hashes: Vec<Hash> = tokens(headers).map(session_hash).collect();
        let mut memory = lock(&self.memory);
        memory.sessions.retain(|s| !hashes.contains(&s.token));
    }

    /// Ends every session but this one.
    pub fn end_others(&self, keep: &Hash) {
        lock(&self.memory).sessions.retain(|s| s.token == *keep);
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn with_cookie(auth: &Auth, token: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(PAGE_HEADER, auth.page_secret(token).parse().unwrap());
        let value = format!("other=1; {COOKIE}={token}");
        headers.insert(header::COOKIE, HeaderValue::from_str(&value).unwrap());
        headers
    }

    fn login(auth: &Auth, code: &str, now: Instant) -> Result<String, Denied> {
        auth.check_code(code, now)?;
        let stored = stored_code(&auth.dir).unwrap();
        Ok(auth.open_session(stored, "localhost", now))
    }

    fn accepted(auth: &Auth, code: &str, now: Instant) -> String {
        login(auth, code, now).expect("the code was refused")
    }

    fn is_open(auth: &Auth, token: &str, now: Instant) -> bool {
        let headers = with_cookie(auth, token);
        auth.session(&headers, "localhost", now).is_some()
    }

    #[test]
    fn a_code_is_forgiving_and_only_its_hash_is_stored() {
        let dir = tempfile::tempdir().unwrap();
        let code = make_code(dir.path()).unwrap();
        let letters = code.replace('-', "");
        assert_eq!(letters.len(), 26);
        assert!(letters.bytes().all(|b| ALPHABET.contains(&b)));
        let stored = fs::read_to_string(dir.path().join(CODE_FILE)).unwrap();
        assert!(!stored.contains(&code) && !stored.contains(&letters));
        assert_eq!(unhex(&stored), Some(code_hash(&code)));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let meta = fs::metadata(dir.path().join(CODE_FILE)).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        }
        let auth = Auth::new(dir.path().into());
        let typed = format!(" {} ", letters.to_uppercase());
        accepted(&auth, &typed, Instant::now());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn sessions_are_hashed_expire_and_are_limited() {
        let dir = tempfile::tempdir().unwrap();
        let code = make_code(dir.path()).unwrap();
        let auth = Auth::new(dir.path().into());
        let start = Instant::now();
        let first = accepted(&auth, &code, start);
        assert_eq!(first.len(), 32, "128 bits");
        assert_eq!(lock(&auth.memory).sessions[0].token, session_hash(&first));
        // Not the token itself, in any form
        let kept = lock(&auth.memory).sessions[0].token;
        assert_ne!(kept[..16], unhex::<16>(&first).unwrap());
        assert_ne!(kept, first.as_bytes());
        let later = start + SESSION_LIFE - Duration::from_secs(1);
        assert!(is_open(&auth, &first, later));
        assert!(!is_open(&auth, "made up", later));
        assert!(!is_open(&auth, &first, start + SESSION_LIFE));

        let tokens: Vec<String> = (0..=MAX_SESSIONS)
            .map(|_| accepted(&auth, &code, start))
            .collect();
        assert!(!is_open(&auth, &tokens[0], start));
        assert!(is_open(&auth, &tokens[1], start));
        auth.logout(&with_cookie(&auth, &tokens[1]));
        assert!(!is_open(&auth, &tokens[1], start));
        assert!(is_open(&auth, &tokens[2], start));
    }

    #[test]
    fn a_new_code_ends_older_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let old = make_code(dir.path()).unwrap();
        let auth = Auth::new(dir.path().into());
        let now = Instant::now();
        let token = accepted(&auth, &old, now);
        let new = make_code(dir.path()).unwrap();
        assert!(!is_open(&auth, &token, now));
        assert!(login(&auth, &old, now) == Err(Denied::Wrong));
        accepted(&auth, &new, now);
    }

    #[test]
    fn wrong_codes_are_limited_but_never_lock_the_right_one_out() {
        let dir = tempfile::tempdir().unwrap();
        let code = make_code(dir.path()).unwrap();
        let auth = Auth::new(dir.path().into());
        let start = Instant::now();
        for _ in 0..MAX_WRONG {
            assert!(login(&auth, "wrong", start) == Err(Denied::Wrong));
        }
        assert!(login(&auth, "wrong", start) == Err(Denied::TooMany));
        accepted(&auth, &code, start);
        let almost = start + WRONG_WINDOW - Duration::from_secs(1);
        assert!(login(&auth, "wrong", almost) == Err(Denied::TooMany));
        let later = start + WRONG_WINDOW;
        assert!(login(&auth, "wrong", later) == Err(Denied::Wrong));
    }

    /// Another program on this machine gets the cookie as soon as the browser visits it.
    #[test]
    fn a_cookie_alone_opens_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let code = make_code(dir.path()).unwrap();
        let auth = Auth::new(dir.path().into());
        let now = Instant::now();
        let [token, other] = [(); 2].map(|()| accepted(&auth, &code, now));
        let mut headers = with_cookie(&auth, &token);
        assert!(auth.session(&headers, "localhost", now).is_some());
        for wrong in ["", &token, &auth.page_secret(&other)] {
            headers.insert(PAGE_HEADER, wrong.parse().unwrap());
            assert!(auth.session(&headers, "localhost", now).is_none());
        }
        headers.remove(PAGE_HEADER);
        assert!(auth.session(&headers, "localhost", now).is_none());
    }

    #[test]
    fn hashes_are_compared_completely() {
        let a = [7; 32];
        for at in [0, 31] {
            let mut b = a;
            b[at] ^= 1;
            assert!(!is_same(&a, &b));
        }
        assert!(is_same(&a, &a));
    }

    #[test]
    fn a_port_is_not_part_of_the_name() {
        assert_eq!(without_port("localhost"), Some("localhost"));
        assert_eq!(without_port("127.0.0.1:80"), Some("127.0.0.1"));
        assert_eq!(without_port("[::1]:5476"), Some("[::1]"));
        assert_eq!(without_port("[::1]"), Some("[::1]"));
        for wrong in ["localhost:", "localhost:a", "[::1]x", "a:1:2", "[::1"] {
            assert_eq!(without_port(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_host_name_is_checked_before_it_is_stored() {
        let dir = tempfile::tempdir().unwrap();
        for wrong in ["", "a b", "https://a.example", "a.example:1", "a/b"] {
            assert!(write_host(dir.path(), Some(wrong)).is_err(), "{wrong}");
        }
        write_host(dir.path(), Some("Val.Example.com")).unwrap();
        let stored = fs::read_to_string(dir.path().join(HOST_FILE)).unwrap();
        assert_eq!(stored, "val.example.com");
        write_host(dir.path(), None).unwrap();
        write_host(dir.path(), None).unwrap();
    }
}
