use core::fmt;

use super::Domain;

/// Length of the secret seed that every key is derived from.
pub const SEED_LEN: usize = 32;

/// A signature algorithm that accounts can select through `sig_type`.
///
/// Keys and signatures are parsed before use so that a node can cache a parsed
/// public key: expanding it costs a large share of a single verification.
pub trait SignatureScheme {
    /// Value of the `sig_type` field in transactions.
    const SIG_TYPE: u8;
    const PUBLIC_KEY_LEN: usize;
    const SIGNATURE_LEN: usize;

    type SecretKey;
    type PublicKey;

    fn secret_key_from_seed(seed: &[u8; SEED_LEN]) -> Self::SecretKey;

    /// Encoded public key belonging to `secret_key`.
    fn public_key_bytes(secret_key: &Self::SecretKey) -> Vec<u8>;

    fn parse_public_key(bytes: &[u8]) -> Result<Self::PublicKey, CryptoError>;

    /// Signs `message` for `domain`.
    ///
    /// `randomness` should come from the operating system (hedged signing). It
    /// protects against fault attacks but is not needed for unforgeability, so
    /// an all-zero value still yields a valid, deterministic signature.
    fn sign(
        secret_key: &Self::SecretKey,
        domain: Domain,
        message: &[u8],
        randomness: &[u8; 32],
    ) -> Vec<u8>;

    fn verify(
        public_key: &Self::PublicKey,
        domain: Domain,
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), CryptoError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    /// The public key has the wrong length.
    MalformedPublicKey,
    /// The signature has the wrong length or a non-canonical encoding.
    MalformedSignature,
    /// The signature is well formed but does not match the key and message.
    InvalidSignature,
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MalformedPublicKey => "malformed public key",
            Self::MalformedSignature => "malformed signature",
            Self::InvalidSignature => "invalid signature",
        })
    }
}

impl std::error::Error for CryptoError {}
