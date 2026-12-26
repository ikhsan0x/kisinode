//! Small signatures for sessions: 256 one-time keys under one root.
//!
//! The structure is that of XMSS (RFC 8391) with short parameters: Winternitz chains
//! of 255 steps with 16 bytes per link, and a Merkle tree with 256 leaves. Only
//! SHA3-256 is used, so it is as safe from quantum computers as the hash is. One
//! signature has 433 bytes instead of the 2,420 of ML-DSA-44. See kips/kip-3.md.
//!
//! **A key must never sign two different messages.** Everybody could then combine
//! both signatures to a third one. The transaction number of the account decides which
//! key is used, and signing is deterministic, so repeating it is harmless.

use borsh::{BorshDeserialize, BorshSerialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::{CryptoError, SEED_LEN, tagged_hash};
use crate::crypto::{Hash, sha3_256};

/// Keys under one root.
pub const KEYS: usize = 256;
const HEIGHT: usize = 8;
const LEN: usize = 16;
/// One for each byte of the digest, and two for the checksum.
const CHAINS: usize = LEN + 2;
/// Longest way that all chains of the digest may have left together. The signer tries
/// salts until it is short enough. So nobody can make signatures that take much longer
/// to check than usual.
const MAX_STEPS: u16 = 1_250;

type Node = [u8; LEN];

/// Stands for all keys of one session.
pub type Root = Node;

/// Signature with key number `index`.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct OneTimeSignature {
    pub index: u8,
    salt: Node,
    chains: [Node; CHAINS],
    path: [Node; HEIGHT],
}

/// What makes the hashes of one session different from those of all others, so that
/// an attacker cannot work on many of them at once.
#[derive(Clone, Copy)]
struct Prefix(Node);

impl Prefix {
    fn new(owner: &[u8], number: u64) -> Self {
        let parts = [owner, &number.to_le_bytes()];
        Self(short(tagged_hash("KISI-v1/session-key", &parts)))
    }

    /// Goes from one position of a chain to a later one.
    fn walk(&self, key: u8, chain: usize, from: u8, to: u8, mut link: Node) -> Node {
        for position in from..to {
            let place = [0, key, chain as u8, position];
            link = short(sha3_256(&[&self.0, &place, &link]));
        }
        link
    }

    fn leaf(&self, key: u8, ends: &[Node; CHAINS]) -> Node {
        short(sha3_256(&[&self.0, &[1, key, 0, 0], ends.as_flattened()]))
    }

    fn join(&self, level: usize, index: usize, left: &Node, right: &Node) -> Node {
        let place = [2, index as u8, level as u8, 0];
        short(sha3_256(&[&self.0, &place, left, right]))
    }

    /// Where the signature leaves each chain, or `None` if checking would take too
    /// long.
    fn digits(&self, key: u8, salt: &Node, message: &Hash) -> Option<[u8; CHAINS]> {
        let parts: [&[u8]; 4] = [&self.0, &[key], salt, message];
        let digest: Node = short(tagged_hash("KISI-v1/session-message", &parts));
        let left: u16 = digest.iter().map(|digit| u16::from(u8::MAX - digit)).sum();
        let mut digits = [0; CHAINS];
        digits[..LEN].copy_from_slice(&digest);
        // Rises whenever a digit falls, so no signature can be turned into another
        digits[LEN..].copy_from_slice(&left.to_be_bytes());
        (left <= MAX_STEPS).then_some(digits)
    }
}

fn short(hash: Hash) -> Node {
    hash[..LEN].try_into().expect("shorter than a hash")
}

impl OneTimeSignature {
    /// Encoded size.
    pub const LEN: usize = 1 + LEN * (1 + CHAINS + HEIGHT);

    /// Whether the owner of `root` has signed. `owner` and `number` name the session.
    pub fn verify(
        &self,
        root: &Root,
        owner: &[u8],
        number: u64,
        message: &Hash,
    ) -> Result<(), CryptoError> {
        let prefix = Prefix::new(owner, number);
        let key = self.index;
        let digits = prefix.digits(key, &self.salt, message);
        let digits = digits.ok_or(CryptoError::MalformedSignature)?;
        let mut ends = self.chains;
        for (chain, (link, from)) in ends.iter_mut().zip(digits).enumerate() {
            *link = prefix.walk(key, chain, from, u8::MAX, *link);
        }
        let mut node = prefix.leaf(key, &ends);
        let mut index = usize::from(key);
        for (level, other) in self.path.iter().enumerate() {
            let (left, right) = match index % 2 {
                0 => (&node, other),
                _ => (other, &node),
            };
            index /= 2;
            node = prefix.join(level, index, left, right);
        }
        (node == *root)
            .then_some(())
            .ok_or(CryptoError::InvalidSignature)
    }
}

/// All keys of one session. Making them takes about a second in a browser.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct OneTimeKeys {
    seed: [u8; SEED_LEN],
    prefix: Node,
    /// The tree, from the leaves to the root.
    #[zeroize(skip)]
    levels: Vec<Vec<Node>>,
}

impl OneTimeKeys {
    /// `seed` has to be random and secret. `owner` and `number` name the session.
    pub fn new(seed: [u8; SEED_LEN], owner: &[u8], number: u64) -> Self {
        let prefix = Prefix::new(owner, number);
        let leaf = |key: u8| {
            let ends = std::array::from_fn(|chain| {
                prefix.walk(key, chain, 0, u8::MAX, secret(&seed, key, chain))
            });
            prefix.leaf(key, &ends)
        };
        let mut levels = vec![(0..=u8::MAX).map(leaf).collect::<Vec<_>>()];
        for level in 0..HEIGHT {
            let pairs = levels[level].chunks(2).enumerate();
            let above = pairs.map(|(i, pair)| prefix.join(level, i, &pair[0], &pair[1]));
            levels.push(above.collect());
        }
        Self {
            seed,
            prefix: prefix.0,
            levels,
        }
    }

    pub fn root(&self) -> Root {
        self.levels[HEIGHT][0]
    }

    /// Signs with key number `index`. The same message always gives the same
    /// signature. **Never call this for two messages with the same index.**
    pub fn sign(&self, index: u8, message: &Hash) -> OneTimeSignature {
        let prefix = Prefix(self.prefix);
        let try_salt = |attempt: u32| {
            let attempt = attempt.to_le_bytes();
            let parts: [&[u8]; 4] = [&self.seed, &[index], message, &attempt];
            let salt = short(tagged_hash("KISI-v1/session-salt", &parts));
            Some((salt, prefix.digits(index, &salt, message)?))
        };
        // One of 260 fits
        let found = (0..=u32::MAX).find_map(try_salt);
        let (salt, digits) = found.expect("four billion salts are enough");
        let chains = std::array::from_fn(|chain| {
            let secret = secret(&self.seed, index, chain);
            prefix.walk(index, chain, 0, digits[chain], secret)
        });
        let path = std::array::from_fn(|level| {
            let place = usize::from(index) >> level;
            self.levels[level][place ^ 1]
        });
        OneTimeSignature {
            index,
            salt,
            chains,
            path,
        }
    }
}

fn secret(seed: &[u8; SEED_LEN], key: u8, chain: usize) -> Node {
    let parts: [&[u8]; 2] = [seed, &[key, chain as u8]];
    short(tagged_hash("KISI-v1/session-secret", &parts))
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;

    const OWNER: &[u8] = &[7; 20];

    #[test]
    fn only_the_right_message_key_and_session_verify() {
        let keys = OneTimeKeys::new([1; 32], OWNER, 5);
        let (root, message) = (keys.root(), [9; 32]);
        for index in [0, 1, 77, 254, 255] {
            let signature = keys.sign(index, &message);
            assert_eq!(borsh::to_vec(&signature).unwrap().len(), 433);
            assert_eq!(signature.verify(&root, OWNER, 5, &message), Ok(()));
            // Repeating it gives nothing away
            assert!(signature == keys.sign(index, &message));
            assert!(signature.verify(&root, OWNER, 5, &[8; 32]).is_err());
            assert!(signature.verify(&root, OWNER, 6, &message).is_err());
            assert!(signature.verify(&root, &[8; 20], 5, &message).is_err());
            assert!(signature.verify(&[0; 16], OWNER, 5, &message).is_err());
            let mut moved = signature.clone();
            moved.index ^= 1;
            assert!(moved.verify(&root, OWNER, 5, &message).is_err());
        }
    }

    /// From kips/reference/session_keys.py, which shares no code with this file. If one
    /// of them changes, nobody can use an open session anymore.
    #[test]
    fn another_program_makes_the_same_signatures() {
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let keys = OneTimeKeys::new([1; 32], OWNER, 5);
        assert_eq!(hex(&keys.root()), "8764c6de7358127d78cdd1f01a047b41");
        for (index, message, expected) in [
            (
                0,
                [0x11; 32],
                "dbc3d3bfd3df42aba27cd91696d4872653057a6385e2d9a8d1cac8ca69805456",
            ),
            (
                77,
                [0x22; 32],
                "793c9542cb2006b6c90f08d9080d6fc7b991ce16f9f06e379a29b62926375693",
            ),
            (
                255,
                [0x33; 32],
                "79a8f2b09473c6a0177a56a2580fbb1b55606222a195b8539b3f80125247e859",
            ),
        ] {
            let signature = borsh::to_vec(&keys.sign(index, &message)).unwrap();
            assert_eq!(hex(&sha3_256(&[&signature])), expected);
        }
    }

    #[test]
    fn every_byte_of_a_signature_matters() {
        let keys = OneTimeKeys::new([2; 32], OWNER, 0);
        let message = [3; 32];
        let encoded = borsh::to_vec(&keys.sign(200, &message)).unwrap();
        for i in 0..encoded.len() {
            let mut changed = encoded.clone();
            changed[i] ^= 1;
            let changed: OneTimeSignature = borsh::from_slice(&changed).unwrap();
            assert!(changed.verify(&keys.root(), OWNER, 0, &message).is_err());
        }
    }

    #[test]
    fn signatures_that_are_slow_to_check_are_refused() {
        let prefix = Prefix::new(OWNER, 0);
        let fits = |i: u32| {
            let mut salt = [0; LEN];
            salt[..4].copy_from_slice(&i.to_le_bytes());
            prefix.digits(0, &salt, &[0; 32]).is_some()
        };
        let share = (0..20_000).filter(|i| fits(*i)).count();
        assert!((40..120).contains(&share), "{share} of 20,000 fit");
    }
}
