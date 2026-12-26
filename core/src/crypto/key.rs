use std::fmt;

use borsh::{BorshDeserialize, BorshSerialize};

use super::{CryptoError, Domain, MlDsa44, OneTimeSignature, SEED_LEN, SignatureScheme};

// The numbers below are the `sig_type` from docs/PLAN.md. They come first in the
// encoding, so an unknown algorithm or a wrong length fails while decoding.
// Number 2 is reserved for ML-DSA-65. Numbers 3 and 4 only make sense for
// transactions, and never match a public key.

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
    /// Made with a key of a session, see [`crate::session`].
    Session(Box<OneTimeSignature>) = 3,
    /// Of the sender, and of the account that pays the fee.
    Sponsored {
        sender: SenderSignature,
        sponsor: Box<[u8; MlDsa44::SIGNATURE_LEN]>,
    } = 4,
}

/// The part of a sponsored transaction that its sender has signed. A type of its own,
/// because a [`Signature`] inside of another could go on without end.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum SenderSignature {
    MlDsa44(Box<[u8; MlDsa44::SIGNATURE_LEN]>) = MlDsa44::SIG_TYPE,
    Session(Box<OneTimeSignature>) = 3,
}

impl Signature {
    /// Splits it into the signature of the sender and that of the sponsor.
    pub fn into_parts(self) -> (Self, Option<Self>) {
        match self {
            Self::Sponsored { sender, sponsor } => {
                let sender = match sender {
                    SenderSignature::MlDsa44(bytes) => Self::MlDsa44(bytes),
                    SenderSignature::Session(signature) => Self::Session(signature),
                };
                (sender, Some(Self::MlDsa44(sponsor)))
            }
            own => (own, None),
        }
    }

    /// The part that was made with a key of a session, if there is one.
    pub fn in_session(&self) -> Option<&OneTimeSignature> {
        match self {
            Self::Session(own)
            | Self::Sponsored {
                sender: SenderSignature::Session(own),
                ..
            } => Some(own),
            _ => None,
        }
    }

    /// Adds the signature of the account that pays the fee. `None` if one of them is
    /// not possible there.
    pub fn with_sponsor(self, sponsor: Self) -> Option<Self> {
        let sender = match self {
            Self::MlDsa44(bytes) => SenderSignature::MlDsa44(bytes),
            Self::Session(signature) => SenderSignature::Session(signature),
            Self::Sponsored { .. } => return None,
        };
        match sponsor {
            Self::MlDsa44(sponsor) => Some(Self::Sponsored { sender, sponsor }),
            _ => None,
        }
    }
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
            (Self::MlDsa44(_), _) => Err(CryptoError::InvalidSignature),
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
            Self::Session(signature) => write!(f, "Session(key {})", signature.index),
            Self::Sponsored { sender, sponsor } => {
                write!(f, "{sender:?} and ")?;
                abbreviate(f, "MlDsa44", &**sponsor)
            }
        }
    }
}

impl fmt::Debug for SenderSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MlDsa44(bytes) => abbreviate(f, "MlDsa44", &**bytes),
            Self::Session(signature) => write!(f, "Session(key {})", signature.index),
        }
    }
}
