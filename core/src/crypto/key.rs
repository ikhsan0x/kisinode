use std::fmt;

use borsh::{BorshDeserialize, BorshSerialize};

use super::{CryptoError, Domain, MlDsa44, SEED_LEN, SignatureScheme};

// The numbers below are the `sig_type` from docs/PLAN.md. They come first in the
// encoding, so an unknown algorithm or a wrong length fails while decoding.
// Number 2 is reserved for ML-DSA-65.

/// A public key together with its algorithm.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum PublicKey {
    MlDsa44(Box<[u8; MlDsa44::PUBLIC_KEY_LEN]>) = MlDsa44::SIG_TYPE,
}

/// A signature together with its algorithm.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Signature {
    MlDsa44(Box<[u8; MlDsa44::SIGNATURE_LEN]>) = MlDsa44::SIG_TYPE,
}

/// A secret key together with its algorithm. Erased from memory when dropped.
pub enum SecretKey {
    MlDsa44(Box<<MlDsa44 as SignatureScheme>::SecretKey>),
}

impl PublicKey {
    pub fn verify(
        &self,
        domain: Domain,
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), CryptoError> {
        match (self, signature) {
            (Self::MlDsa44(key), Signature::MlDsa44(signature)) => {
                let key = MlDsa44::parse_public_key(&**key)?;
                MlDsa44::verify(&key, domain, message, &**signature)
            }
        }
    }
}

impl SecretKey {
    pub fn ml_dsa_44(seed: &[u8; SEED_LEN]) -> Self {
        Self::MlDsa44(Box::new(MlDsa44::secret_key_from_seed(seed)))
    }

    pub fn public_key(&self) -> PublicKey {
        match self {
            Self::MlDsa44(key) => PublicKey::MlDsa44(boxed(MlDsa44::public_key_bytes(key))),
        }
    }

    /// See [`SignatureScheme::sign`] for what `randomness` is for.
    pub fn sign(&self, domain: Domain, message: &[u8], randomness: &[u8; 32]) -> Signature {
        match self {
            Self::MlDsa44(key) => {
                Signature::MlDsa44(boxed(MlDsa44::sign(key, domain, message, randomness)))
            }
        }
    }
}

fn boxed<const N: usize>(bytes: Vec<u8>) -> Box<[u8; N]> {
    bytes
        .try_into()
        .expect("the scheme returns its own fixed length")
}

/// Shows the algorithm and the first bytes. Full keys only drown out logs.
fn abbreviate(f: &mut fmt::Formatter<'_>, name: &str, bytes: &[u8]) -> fmt::Result {
    write!(f, "{name}(")?;
    bytes[..4].iter().try_for_each(|b| write!(f, "{b:02x}"))?;
    f.write_str("..)")
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MlDsa44(bytes) => abbreviate(f, "MlDsa44", &**bytes),
        }
    }
}

impl fmt::Debug for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MlDsa44(bytes) => abbreviate(f, "MlDsa44", &**bytes),
        }
    }
}
