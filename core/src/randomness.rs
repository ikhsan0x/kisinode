//! Numbers that nobody can guess, for contracts and for the order of the validators.
//!
//! Every validator hashes a secret a thousand times, and shows the last link of this
//! chain when it checks in. For each block that it builds, it has to show the link
//! before the last one that was shown. It has no choice which one that is, and nobody
//! else can know it before. All links are mixed into one number. Only hashes are used,
//! so quantum computers do not help. See kips/kip-4.md.

use borsh::{BorshDeserialize, BorshSerialize};

use crate::crypto::{Domain, Hash, SecretKey, tagged_hash};

/// Links that one check-in is good for. More than there are blocks in a period.
pub const LINKS: u16 = 1_024;

/// The part of a header about randomness. All zero before there is any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Random {
    /// The link of the validator that built the block. Zero if it had none.
    pub reveal: Hash,
    /// Everything that was shown so far. What contracts get.
    pub mix: Hash,
}

impl Random {
    /// The number of a block on top of one with `parent`. `parent_id` is only used if
    /// the builder had nothing to show, and is `None` from KIP-20 on: whoever built the
    /// parent could try many contents for it until the number fits.
    pub(crate) fn next(parent: &Self, parent_id: Option<&Hash>, height: u64, reveal: Hash) -> Self {
        let height = height.to_le_bytes();
        let has_link = reveal != Hash::default();
        let fresh = if has_link { Some(&reveal) } else { parent_id };
        let mix = match fresh {
            Some(fresh) => tagged_hash("KISI-v1/random-mix", &[&parent.mix, fresh, &height]),
            None => tagged_hash("KISI-v1/random-mix-without-link", &[&parent.mix, &height]),
        };
        Self { reveal, mix }
    }

    /// Stands in for the number of a block that does not exist yet, when somebody
    /// tries out a call.
    pub(crate) fn guess(parent: &Self, parent_id: &Hash) -> Self {
        let mix = tagged_hash("KISI-v1/random-guess", &[&parent.mix, parent_id]);
        Self {
            reveal: Hash::default(),
            mix,
        }
    }
}

/// The link that comes after this one.
pub(crate) fn next_link(link: &Hash) -> Hash {
    tagged_hash("KISI-v1/random-link", &[link])
}

/// The links of one validator. Everything about them follows from its key and the
/// period of the check-in, so a device that has lost its data can go on.
pub struct Links {
    secret: Hash,
}

impl Links {
    pub fn new(key: &SecretKey, network: &Hash, period: u64) -> Self {
        let parts: [&[u8]; 2] = [network, &period.to_le_bytes()];
        let message = tagged_hash("KISI-v1/random-secret", &parts);
        // Without randomness, the same key always signs in the same way
        let signature = key.sign(Domain::Random, &message, &[0; 32]);
        let encoded = borsh::to_vec(&signature).expect("writing to a Vec cannot fail");
        Self {
            secret: tagged_hash("KISI-v1/random-secret", &[&encoded]),
        }
    }

    /// What a check-in shows.
    pub fn commitment(&self) -> Hash {
        self.link(LINKS)
    }

    /// The link to show while there are `left` more.
    pub fn reveal(&self, left: u16) -> Hash {
        self.link(left.saturating_sub(1))
    }

    fn link(&self, steps: u16) -> Hash {
        (0..steps).fold(self.secret, |link, _| next_link(&link))
    }
}

/// What the network knows about the links of one validator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Commitments {
    current: Option<Commitment>,
    /// From the newest check-in. Only counts from the next period on, when nobody can
    /// have known yet what it will be mixed with.
    next: Option<Commitment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Commitment {
    /// Period of the check-in, which [`Links::new`] needs.
    pub period: u64,
    /// The link that was shown last.
    link: Hash,
    /// Links that nobody has seen yet.
    pub left: u16,
}

impl Commitments {
    /// The links that count in `period`. `None` if there are none left.
    pub fn active(&self, period: u64) -> Option<Commitment> {
        let started = |commitment: &Commitment| commitment.period < period;
        let active = self.next.filter(started).or(self.current);
        active.filter(|commitment| commitment.left > 0)
    }

    pub(crate) fn commit(&mut self, period: u64, link: Hash) {
        self.current = self.active(period);
        self.next = Some(Commitment {
            period,
            link,
            left: LINKS,
        });
    }

    /// Takes the next link. `false` if it is not the right one.
    pub(crate) fn show(&mut self, period: u64, reveal: Hash) -> bool {
        let Some(mut active) = self.active(period) else {
            return reveal == Hash::default();
        };
        if next_link(&reveal) != active.link {
            return false;
        }
        active.link = reveal;
        active.left -= 1;
        if self.next.is_some_and(|next| next.period == active.period) {
            self.next = None;
        }
        self.current = Some(active);
        true
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;

    /// From kips/reference/session_keys.py, which shares no code with this file.
    #[test]
    fn another_program_gets_the_same_numbers() {
        let hex = |bytes: &Hash| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let links = Links { secret: [9; 32] };
        assert_eq!(
            hex(&links.commitment()),
            "91dcab05a6bee4f6c72a9fdf8145d96642d2d12bb0280be38869ef8f31153209"
        );
        let parent = Random {
            reveal: [8; 32],
            mix: [1; 32],
        };
        let mix = |reveal| hex(&Random::next(&parent, Some(&[3; 32]), 7, reveal).mix);
        assert_eq!(
            mix([2; 32]),
            "f8bb077f92185c373b80c20d7af267170733bf29edbf00b543aafb05240fd1b0"
        );
        assert_eq!(
            mix([0; 32]),
            "b83379d2847799d699a441ee5035bd8efc4f39280b09fc9c819ecf50c7d6765e"
        );
    }

    #[test]
    fn links_can_only_be_shown_in_order() {
        let links = Links::new(&SecretKey::ml_dsa_44(&[1; 32]), &[2; 32], 5);
        let mut known = Commitments::default();
        // Nothing to show before the first check-in counts
        assert!(known.show(5, Hash::default()));
        assert!(!known.show(5, [1; 32]));
        known.commit(5, links.commitment());
        assert_eq!(known.active(5), None);
        assert!(known.show(5, Hash::default()));

        for left in (1..=LINKS).rev() {
            assert_eq!(known.active(6).unwrap().left, left);
            assert!(!known.show(6, Hash::default()));
            if left > 1 {
                assert!(!known.show(6, links.reveal(left - 1)));
            }
            assert!(known.show(6, links.reveal(left)));
            assert!(!known.show(6, links.reveal(left)) || left == 1);
        }
        // Whoever has shown everything goes on without
        assert_eq!(known.active(6), None);
        assert!(known.show(6, Hash::default()));
    }

    #[test]
    fn a_new_check_in_counts_from_the_next_period_on() {
        let key = SecretKey::ml_dsa_44(&[1; 32]);
        let [old, new] = [5, 6].map(|period| Links::new(&key, &[2; 32], period));
        assert_ne!(old.commitment(), new.commitment());
        let mut known = Commitments::default();
        known.commit(5, old.commitment());
        assert!(known.show(6, old.reveal(LINKS)));
        known.commit(6, new.commitment());
        assert!(!known.show(6, new.reveal(LINKS)));
        assert!(known.show(6, old.reveal(LINKS - 1)));
        assert!(!known.show(7, old.reveal(LINKS - 2)));
        assert!(known.show(7, new.reveal(LINKS)));
        // Without another check-in, the links simply go on
        assert!(known.show(9, new.reveal(LINKS - 1)));
    }

    #[test]
    fn the_mix_depends_on_every_link() {
        let first = Random::next(&Random::default(), Some(&[1; 32]), 1, [5; 32]);
        assert_eq!(
            first,
            Random::next(&Random::default(), Some(&[9; 32]), 1, [5; 32])
        );
        assert_ne!(
            first.mix,
            Random::next(&Random::default(), Some(&[1; 32]), 1, [6; 32]).mix
        );
        let second = Random::next(&first, Some(&[1; 32]), 2, [7; 32]);
        assert_ne!(
            second.mix,
            Random::next(&Random::default(), Some(&[1; 32]), 2, [7; 32]).mix
        );
        // Without a link, at least the block before makes a difference
        let without = Random::next(&first, Some(&[1; 32]), 2, [0; 32]);
        assert_ne!(
            without.mix,
            Random::next(&first, Some(&[2; 32]), 2, [0; 32]).mix
        );
    }
}
