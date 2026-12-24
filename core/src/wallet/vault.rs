use argon2::{Algorithm, Argon2, Block, Params, Version};
use borsh::{BorshDeserialize, BorshSerialize};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305,
    aead::{Aead, Payload},
};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use super::{PasskeySecret, SeedPhrase};

/// Shortest password a new vault accepts.
pub const MIN_PASSWORD_CHARS: usize = 8;

/// A seed phrase encrypted with a password.
///
/// The password is stretched with Argon2id, which makes guessing expensive, and
/// the words are encrypted with XChaCha20-Poly1305. Both use 256-bit keys, which
/// also resist quantum computers. Safe to store or export, but only as strong as
/// the password.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Vault {
    header: Header,
    /// Encrypted entropy followed by a 16-byte authentication tag.
    sealed: [u8; SeedPhrase::ENTROPY_LEN + 16],
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Header {
    version: u8,
    cost: Cost,
    salt: [u8; 16],
    nonce: [u8; 24],
}

/// How much work one password guess takes. Stored in each vault, so that newer
/// apps can raise it and still open old vaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Cost {
    memory_kib: u32,
    passes: u32,
}

impl Cost {
    /// Second recommendation of RFC 9106, but with one lane, because browsers
    /// cannot compute lanes in parallel.
    const DEFAULT: Self = Self {
        memory_kib: 64 * 1024,
        passes: 3,
    };
    /// For secrets that nobody can guess, where stretching only costs time.
    const NONE: Self = Self {
        memory_kib: 8,
        passes: 1,
    };
    /// Keeps a manipulated file from freezing the app or exhausting memory.
    const MAX: Self = Self {
        memory_kib: 256 * 1024,
        passes: 10,
    };
}

/// Fresh random bytes from the operating system, never used twice.
pub struct VaultRandomness {
    pub salt: [u8; 16],
    pub nonce: [u8; 24],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VaultError {
    #[error("the password must have at least {MIN_PASSWORD_CHARS} characters")]
    PasswordTooShort,
    #[error("the bytes are not a vault, or it was made by a newer app")]
    Malformed,
    #[error("wrong password, or the vault is damaged")]
    WrongPassword,
    #[error("the device does not have enough free memory")]
    OutOfMemory,
}

impl Vault {
    const VERSION: u8 = 1;

    /// Encrypts `phrase`. Slow on purpose, so run it outside the UI thread.
    pub fn seal(
        phrase: &SeedPhrase,
        password: &str,
        randomness: VaultRandomness,
    ) -> Result<Self, VaultError> {
        if password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(VaultError::PasswordTooShort);
        }
        Self::seal_with_cost(phrase, password, randomness, Cost::DEFAULT)
    }

    /// Encrypts `phrase` so that [`PasskeySecret::vault_password`] opens it. Fast.
    pub fn seal_for_passkey(
        phrase: &SeedPhrase,
        passkey: &PasskeySecret,
        randomness: VaultRandomness,
    ) -> Result<Self, VaultError> {
        Self::seal_with_cost(phrase, &passkey.vault_password(), randomness, Cost::NONE)
    }

    fn seal_with_cost(
        phrase: &SeedPhrase,
        password: &str,
        VaultRandomness { salt, nonce }: VaultRandomness,
        cost: Cost,
    ) -> Result<Self, VaultError> {
        let header = Header {
            version: Self::VERSION,
            cost,
            salt,
            nonce,
        };
        let payload = Payload {
            msg: &*phrase.entropy(),
            aad: &header.encode(),
        };
        let sealed = header
            .cipher(password)?
            .encrypt(&header.nonce.into(), payload)
            .expect("32 bytes are far below the size limit");
        Ok(Self {
            header,
            sealed: sealed.try_into().expect("the tag has 16 bytes"),
        })
    }

    pub fn open(&self, password: &str) -> Result<SeedPhrase, VaultError> {
        let payload = Payload {
            msg: &self.sealed,
            aad: &self.header.encode(),
        };
        let entropy = self
            .header
            .cipher(password)?
            .decrypt(&self.header.nonce.into(), payload)
            .map(Zeroizing::new)
            .map_err(|_| VaultError::WrongPassword)?;
        let entropy: &[u8; SeedPhrase::ENTROPY_LEN] = entropy
            .as_slice()
            .try_into()
            .expect("the tag proves that seal made this");
        Ok(SeedPhrase::from_entropy(entropy))
    }

    pub fn encode(&self) -> Vec<u8> {
        borsh::to_vec(self).expect("writing to a Vec cannot fail")
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, VaultError> {
        let vault: Self = borsh::from_slice(bytes).map_err(|_| VaultError::Malformed)?;
        let Header { version, cost, .. } = vault.header;
        let acceptable = version == Self::VERSION
            && cost.memory_kib <= Cost::MAX.memory_kib
            && cost.passes <= Cost::MAX.passes
            && cost.params().is_some();
        if acceptable {
            Ok(vault)
        } else {
            Err(VaultError::Malformed)
        }
    }
}

impl Header {
    /// Authenticated together with the words, so no field can be altered.
    fn encode(&self) -> Vec<u8> {
        borsh::to_vec(self).expect("writing to a Vec cannot fail")
    }

    fn cipher(&self, password: &str) -> Result<XChaCha20Poly1305, VaultError> {
        // Keyboards differ in how they compose characters such as "é". Without
        // this, a password could stop working on another device
        let password = Zeroizing::new(password.nfkc().collect::<String>());
        let params = self.cost.params().expect("checked by decode");
        // Reserve first, since a plain allocation would abort when memory runs out.
        // The blocks reveal the key, so they have to be erased as well
        let mut blocks = Zeroizing::new(Vec::new());
        blocks
            .try_reserve_exact(params.block_count())
            .map_err(|_| VaultError::OutOfMemory)?;
        blocks.resize(params.block_count(), Block::default());
        let mut key = Zeroizing::new([0; 32]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into_with_memory(
                password.as_bytes(),
                &self.salt,
                &mut *key,
                blocks.as_mut_slice(),
            )
            .expect("all lengths are fixed and valid");
        Ok(XChaCha20Poly1305::new(&(*key).into()))
    }
}

impl Cost {
    fn params(self) -> Option<Params> {
        Params::new(self.memory_kib, self.passes, 1, Some(32)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const PASSWORD: &str = "kata sandi é";

    fn cheap_vault() -> Vault {
        let phrase = SeedPhrase::from_entropy(&[0x7f; 32]);
        let randomness = VaultRandomness {
            salt: [1; 16],
            nonce: [2; 24],
        };
        let cost = Cost {
            memory_kib: 8,
            passes: 1,
        };
        Vault::seal_with_cost(&phrase, PASSWORD, randomness, cost).unwrap()
    }

    #[test]
    fn no_byte_can_be_changed_unnoticed() {
        let bytes = cheap_vault().encode();
        assert_eq!(bytes.len(), 1 + 8 + 16 + 24 + 48);
        for position in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[position] ^= 1;
            // The highest bytes of both costs would ask for absurd amounts of work
            let error = Vault::decode(&changed)
                .and_then(|vault| vault.open(PASSWORD))
                .err();
            assert!(error.is_some(), "byte {position}");
        }
        assert!(Vault::decode(&bytes).unwrap().open(PASSWORD).is_ok());
    }

    #[test]
    fn passwords_do_not_depend_on_how_accents_are_typed() {
        let vault = cheap_vault();
        assert!(vault.open("kata sandi e\u{301}").is_ok());
        assert_eq!(
            vault.open("kata sandi e").err(),
            Some(VaultError::WrongPassword)
        );
    }

    #[test]
    fn a_vault_cannot_demand_unlimited_work() {
        let decode = |change: fn(&mut Header)| {
            let mut vault = cheap_vault();
            change(&mut vault.header);
            Vault::decode(&vault.encode()).err()
        };
        assert_eq!(decode(|_| ()), None);
        let malformed = Some(VaultError::Malformed);
        assert_eq!(
            decode(|header| header.cost.memory_kib = u32::MAX),
            malformed
        );
        assert_eq!(decode(|header| header.cost.memory_kib = 0), malformed);
        assert_eq!(decode(|header| header.cost.passes = 1_000), malformed);
        assert_eq!(decode(|header| header.cost.passes = 0), malformed);
        assert_eq!(decode(|header| header.version = 2), malformed);
    }
}
