use std::{fmt, str::FromStr};

use bech32::{Bech32m, Hrp, primitives::decode::CheckedHrpstring};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::crypto::{PublicKey, tagged_hash};

const PREFIX: Hrp = Hrp::parse_unchecked("kisi");

/// Identifies an account. Twenty bytes, because the EVM allows no more.
///
/// Written as Bech32m, for example `kisi1...`. Its checksum always catches up to
/// four mistyped characters, and the prefix keeps users from pasting an address
/// of another blockchain.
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
        let text = bech32::encode::<Bech32m>(PREFIX, &self.0).map_err(|_| fmt::Error)?;
        f.pad(&text)
    }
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
        let decoded = CheckedHrpstring::new::<Bech32m>(text).map_err(|_| AddressError::Invalid)?;
        if decoded.hrp() != PREFIX {
            return Err(AddressError::WrongPrefix);
        }
        let bytes: Vec<u8> = decoded.byte_iter().collect();
        let address = Self(bytes.try_into().map_err(|_| AddressError::Invalid)?);
        // Rejects leftover bits that byte_iter ignores, so that every address has
        // exactly one spelling apart from upper and lower case
        if address.to_string().eq_ignore_ascii_case(text) {
            Ok(address)
        } else {
            Err(AddressError::Invalid)
        }
    }
}
