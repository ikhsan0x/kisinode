use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address,
    crypto::{Hash, PublicKey, tagged_hash},
};

/// How much each validator counts, by its number.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Weights(Vec<u64>);

impl From<Vec<u64>> for Weights {
    fn from(weights: Vec<u64>) -> Self {
        Self(weights)
    }
}

impl Weights {
    fn of(&self, number: u16) -> u64 {
        self.0.get(usize::from(number)).copied().unwrap_or(0)
    }

    pub fn total(&self) -> u128 {
        self.0.iter().map(|weight| u128::from(*weight)).sum()
    }

    /// Whether this weight is more than two thirds of all.
    fn decides(&self, weight: u128) -> bool {
        weight * 3 > self.total() * 2
    }

    fn sum(&self, numbers: impl Iterator<Item = u16>) -> u128 {
        numbers.map(|number| u128::from(self.of(number))).sum()
    }

    /// The fewest of these validators that decide together, or `None` if not even
    /// all of them do. Nobody may appear twice.
    pub fn majority(&self, voters: impl Iterator<Item = u16>) -> Option<BTreeSet<u16>> {
        let mut voters: Vec<u16> = voters.collect();
        voters.sort_by_key(|number| (std::cmp::Reverse(self.of(*number)), *number));
        let (mut chosen, mut weight) = (BTreeSet::new(), 0);
        for number in voters {
            chosen.insert(number);
            weight += u128::from(self.of(number));
            if self.decides(weight) {
                return Some(chosen);
            }
        }
        None
    }

    /// Whether these validators decide together, but would not without any one of
    /// them. Keeps others from making a certificate larger than necessary.
    pub fn is_exact_majority(&self, voters: impl Iterator<Item = u16> + Clone) -> bool {
        let weight = self.sum(voters.clone());
        let lightest = voters.map(|number| u128::from(self.of(number))).min();
        self.decides(weight) && lightest.is_some_and(|least| !self.decides(weight - least))
    }
}

/// The validators that decide on a block. Their order matters, because it numbers
/// them.
///
/// Before staking, a list in the genesis or in an upgrade appoints them. They all
/// have one vote and take turns. Later, their stake decides about both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatorSet {
    keys: Vec<PublicKey>,
    weights: Weights,
    /// Decides who proposes in which slot. Missing if they simply take turns.
    seed: Option<Hash>,
}

/// The stored form of a set that was elected with stake.
#[derive(BorshSerialize, BorshDeserialize)]
struct Elected {
    members: Vec<(PublicKey, u64)>,
    seed: Hash,
}

/// Validators with equal votes.
impl From<Vec<PublicKey>> for ValidatorSet {
    fn from(keys: Vec<PublicKey>) -> Self {
        Self {
            weights: Weights(vec![1; keys.len()]),
            keys,
            seed: None,
        }
    }
}

impl ValidatorSet {
    /// More votes than this no longer reach everybody within a slot.
    pub const MAX_LEN: usize = 32;

    /// Validators with their weights. `seed` has to be new for every set.
    pub fn elected(members: Vec<(PublicKey, u64)>, seed: Hash) -> Self {
        let (keys, weights) = members.into_iter().unzip();
        Self {
            keys,
            weights: Weights(weights),
            seed: Some(seed),
        }
    }

    /// Whether there is anybody, not too many, and nobody twice or without weight.
    pub fn is_valid(&self) -> bool {
        let addresses: BTreeSet<_> = self.addresses().collect();
        (1..=Self::MAX_LEN).contains(&self.keys.len())
            && addresses.len() == self.keys.len()
            && self.weights.0.iter().all(|weight| *weight > 0)
    }

    pub fn keys(&self) -> &[PublicKey] {
        &self.keys
    }

    pub fn addresses(&self) -> impl Iterator<Item = Address> + '_ {
        self.keys.iter().map(Address::from_first_key)
    }

    pub fn weights(&self) -> &Weights {
        &self.weights
    }

    /// Everybody with their weight.
    pub fn members(&self) -> impl Iterator<Item = (Address, u64)> + '_ {
        self.addresses().zip(self.weights.0.iter().copied())
    }

    pub fn key(&self, number: u16) -> Option<&PublicKey> {
        self.keys.get(usize::from(number))
    }

    pub fn number_of(&self, key: &PublicKey) -> Option<u16> {
        let position = self.keys.iter().position(|other| other == key)?;
        position.try_into().ok()
    }

    /// Whether they were elected with stake.
    pub fn is_elected(&self) -> bool {
        self.seed.is_some()
    }

    /// Whether the same validators decide, each with almost the same part of the
    /// votes. Rewards change every weight all the time, but hardly these parts.
    pub(crate) fn is_similar_to(&self, other: &Self) -> bool {
        let (ours, theirs) = (self.weights.total(), other.weights.total());
        let mut pairs = self.weights.0.iter().zip(&other.weights.0);
        self.keys == other.keys
            && pairs.all(|(our, their)| {
                let (our, their) = (u128::from(*our) * theirs, u128::from(*their) * ours);
                // At most a thousandth of all votes
                our.abs_diff(their) <= ours * theirs / 1_000
            })
    }

    /// Number of the validator whose turn it is.
    pub fn proposer(&self, slot: u64) -> u16 {
        let Some(seed) = self.seed else {
            return (slot % self.keys.len() as u64) as u16;
        };
        // Everybody gets a share of the slots that matches the weight, in an order
        // that looks random. Taking turns would need a memory of earlier slots
        let hash = tagged_hash("KISI-v1/turn", &[&seed, &slot.to_le_bytes()]);
        let number = hash
            .first_chunk()
            .map_or(0, |bytes| u128::from_le_bytes(*bytes));
        // The remainder is not perfectly fair, but the difference is far below one
        // slot in the age of the universe
        let mut left = number % self.weights.total();
        for (number, weight) in (0u16..).zip(&self.weights.0) {
            match left.checked_sub(u128::from(*weight)) {
                Some(rest) => left = rest,
                None => return number,
            }
        }
        unreachable!("the rest is smaller than the sum of all weights")
    }

    pub fn proposer_address(&self, slot: u64) -> Address {
        Address::from_first_key(&self.keys[usize::from(self.proposer(slot))])
    }

    /// Identifies the set in block headers.
    pub fn root(&self) -> Hash {
        match self.encode_elected() {
            Some(encoded) => tagged_hash("KISI-v1/elected-validators", &[&encoded]),
            None => {
                let encoded = borsh::to_vec(&self.keys).expect("writing to a Vec cannot fail");
                tagged_hash("KISI-v1/validators", &[&encoded])
            }
        }
    }

    /// `None` for appointed validators, who are part of the genesis or an upgrade.
    pub(crate) fn encode_elected(&self) -> Option<Vec<u8>> {
        let members = self
            .keys
            .iter()
            .cloned()
            .zip(self.weights.0.iter().copied());
        let elected = Elected {
            members: members.collect(),
            seed: self.seed?,
        };
        Some(borsh::to_vec(&elected).expect("writing to a Vec cannot fail"))
    }

    pub(crate) fn decode_elected(bytes: &[u8]) -> anyhow::Result<Self> {
        let Elected { members, seed } = borsh::from_slice(bytes)?;
        Ok(Self::elected(members, seed))
    }
}
