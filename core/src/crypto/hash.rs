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

/// Hashes `parts` for one purpose, named by `tag`.
///
/// The same input gives unrelated hashes under different tags, so a transaction
/// id, for example, can never double as an address. The tag is hashed first to
/// give it a fixed length. The rule about `parts` from [`sha3_256`] applies.
pub fn tagged_hash(tag: &str, parts: &[&[u8]]) -> Hash {
    let mut hasher = Sha3_256::new();
    hasher.update(sha3_256(&[tag.as_bytes()]));
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}
