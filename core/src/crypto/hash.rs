use sha3::{Digest, Sha3_256};

/// A 32-byte SHA3-256 digest.
pub type Hash = [u8; 32];

/// Hashes the concatenation of `parts`.
///
/// Parts are not length-prefixed, so callers must make sure that two different
/// inputs cannot concatenate to the same bytes.
pub fn sha3_256(parts: &[&[u8]]) -> Hash {
    let mut hasher = Sha3_256::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}
