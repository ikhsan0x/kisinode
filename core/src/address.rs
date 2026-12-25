use std::{fmt, str::FromStr};

use bech32::{Bech32m, Hrp, primitives::decode::CheckedHrpstring};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::crypto::{PublicKey, tagged_hash};

const PREFIX: &str = "kisi";
/// Leaves out 0, O, I and l, which look too much like others.
const BASE58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
/// A mistyped address passes once in 4.3 billion times.
const CHECKSUM_LEN: usize = 4;
const PAYLOAD_LEN: usize = Address::LEN + CHECKSUM_LEN;
/// Digits that the largest payload needs. Smaller ones start with `1`, so that every
/// address has the same length.
const DIGITS: usize = 33;

/// Identifies an account. Twenty bytes, because the EVM allows no more.
///
/// Written as `kisi` and 33 characters in Base58, which hold the address and a
/// checksum. The prefix keeps users from pasting an address of another blockchain.
/// Until December 2026 it was written in Bech32m, with 43 characters. Those are
/// still read.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize)]
pub struct Address([u8; Self::LEN]);

impl Address {
    pub const LEN: usize = 20;

    /// Address of an account whose *first* key is `key`. It stays the same when
    /// the account later switches to another key.
    pub fn from_first_key(key: &PublicKey) -> Self {
        let encoded = borsh::to_vec(key).expect("writing to a Vec cannot fail");
        let hash = tagged_hash("KISI-v1/address", &[&encoded]);
        let (address, _) = hash.split_first_chunk().expect("a hash has 32 bytes");
        Self(*address)
    }

    pub const fn from_bytes(bytes: [u8; Self::LEN]) -> Self {
        Self(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; Self::LEN] {
        &self.0
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rest = [0; PAYLOAD_LEN];
        rest[..Self::LEN].copy_from_slice(&self.0);
        rest[Self::LEN..].copy_from_slice(&checksum(&self.0));
        let mut text = [0; PREFIX.len() + DIGITS];
        text[..PREFIX.len()].copy_from_slice(PREFIX.as_bytes());
        for digit in text[PREFIX.len()..].iter_mut().rev() {
            *digit = BASE58[usize::from(divide(&mut rest))];
        }
        f.pad(str::from_utf8(&text).map_err(|_| fmt::Error)?)
    }
}

fn checksum(address: &[u8; Address::LEN]) -> [u8; CHECKSUM_LEN] {
    let hash = tagged_hash("KISI-v1/address-text", &[address]);
    let (checksum, _) = hash.split_first_chunk().expect("a hash has 32 bytes");
    *checksum
}

/// Divides a big-endian number by 58, and returns the remainder.
fn divide(number: &mut [u8; PAYLOAD_LEN]) -> u8 {
    let mut remainder = 0;
    for byte in number {
        let value = remainder * 256 + u32::from(*byte);
        // Both are small enough, because the remainder is always below 58
        *byte = (value / 58) as u8;
        remainder = value % 58;
    }
    remainder as u8
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("the address is mistyped or incomplete")]
    Invalid,
    #[error("the address belongs to another blockchain")]
    WrongPrefix,
}

impl FromStr for Address {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<Self, AddressError> {
        match text.strip_prefix(PREFIX) {
            Some(digits) if digits.len() == DIGITS => read_base58(digits.as_bytes()),
            _ => read_bech32(text),
        }
    }
}

fn read_base58(digits: &[u8]) -> Result<Address, AddressError> {
    let mut payload = [0; PAYLOAD_LEN];
    for digit in digits {
        let value = BASE58.iter().position(|known| known == digit);
        let mut carry = value.ok_or(AddressError::Invalid)? as u32;
        for byte in payload.iter_mut().rev() {
            carry += u32::from(*byte) * 58;
            *byte = (carry % 256) as u8;
            carry /= 256;
        }
        // Too large, or one address could be written in two ways
        if carry > 0 {
            return Err(AddressError::Invalid);
        }
    }
    let (address, rest) = payload.split_first_chunk().ok_or(AddressError::Invalid)?;
    if checksum(address) == rest {
        Ok(Address(*address))
    } else {
        Err(AddressError::Invalid)
    }
}

/// The way in which addresses were written before.
fn read_bech32(text: &str) -> Result<Address, AddressError> {
    let decoded = CheckedHrpstring::new::<Bech32m>(text).map_err(|_| AddressError::Invalid)?;
    let prefix = Hrp::parse_unchecked(PREFIX);
    if decoded.hrp() != prefix {
        return Err(AddressError::WrongPrefix);
    }
    let bytes: Vec<u8> = decoded.byte_iter().collect();
    let address = Address(bytes.try_into().map_err(|_| AddressError::Invalid)?);
    // Rejects leftover bits that byte_iter ignores, so that every address has
    // exactly one spelling apart from upper and lower case
    let same = bech32::encode::<Bech32m>(prefix, &address.0)
        .is_ok_and(|right| right.eq_ignore_ascii_case(text));
    if same {
        Ok(address)
    } else {
        Err(AddressError::Invalid)
    }
}
