use bip39::{Language, Mnemonic};
use zeroize::Zeroizing;

use crate::crypto::{MlDsa44, SecretKey, SignatureScheme, tagged_hash};

/// The 24 English words (BIP-39) that every key of a wallet is derived from.
///
/// Whoever has the words has the money. This type therefore has no `Debug`, and
/// it is erased from memory when dropped.
pub struct SeedPhrase(Mnemonic);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PhraseError {
    #[error("expected 24 words, found {0}")]
    WrongWordCount(usize),
    /// Position of the word, counted from zero.
    #[error("word number {} is not in the word list", .0 + 1)]
    UnknownWord(usize),
    #[error("all words exist, but one is wrong or two are swapped")]
    WrongChecksum,
}

impl SeedPhrase {
    pub const WORDS: usize = 24;
    pub const ENTROPY_LEN: usize = 32;

    /// Creates a phrase. `entropy` must come from the operating system.
    pub fn from_entropy(entropy: &[u8; Self::ENTROPY_LEN]) -> Self {
        Self(Mnemonic::from_entropy(entropy).expect("256 bits is a valid length"))
    }

    /// Reads a phrase typed by a user, ignoring case and extra spaces.
    pub fn parse(text: &str) -> Result<Self, PhraseError> {
        let text = Zeroizing::new(text.to_lowercase());
        let words = text.split_whitespace().count();
        if words != Self::WORDS {
            return Err(PhraseError::WrongWordCount(words));
        }
        Mnemonic::parse_in_normalized(Language::English, &text)
            .map(Self)
            .map_err(|error| match error {
                bip39::Error::UnknownWord(index) => PhraseError::UnknownWord(index),
                _ => PhraseError::WrongChecksum,
            })
    }

    pub fn words(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.words()
    }

    /// Words that a phrase may contain, for completing what a user types.
    pub fn words_with_prefix(prefix: &str) -> impl Iterator<Item = &'static str> {
        let prefix = prefix.to_lowercase();
        let words = Language::English.word_list().iter().copied();
        words.filter(move |word| word.starts_with(&prefix))
    }

    pub(super) fn entropy(&self) -> Zeroizing<[u8; Self::ENTROPY_LEN]> {
        let (bytes, _) = self.0.to_entropy_array();
        let bytes = Zeroizing::new(bytes);
        let mut entropy = Zeroizing::new([0; Self::ENTROPY_LEN]);
        entropy.copy_from_slice(&bytes[..Self::ENTROPY_LEN]);
        entropy
    }

    /// Derives a key. The same phrase always gives the same keys, so the words
    /// are a complete backup.
    ///
    /// `generation` starts at 0 and grows by one whenever the account rotates
    /// its key. There is no public derivation as in BIP-32, because ML-DSA has
    /// no safe way to derive public keys on their own.
    pub(super) fn key(&self, account: u32, generation: u32) -> SecretKey {
        let seed = Zeroizing::new(self.0.to_seed_normalized(""));
        // Every part has a fixed length, as tagged_hash requires
        let key_seed = Zeroizing::new(tagged_hash(
            "KISI-v1/key",
            &[
                &*seed,
                &[MlDsa44::SIG_TYPE],
                &account.to_be_bytes(),
                &generation.to_be_bytes(),
            ],
        ));
        SecretKey::ml_dsa_44(&key_seed)
    }
}
