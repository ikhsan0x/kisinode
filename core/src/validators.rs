use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address,
    crypto::{Hash, PublicKey, tagged_hash},
};

/// The validators that decide on a block, all with one vote each. Their order
/// matters: it numbers them and decides who proposes when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct ValidatorSet(Vec<PublicKey>);

impl From<Vec<PublicKey>> for ValidatorSet {
    fn from(keys: Vec<PublicKey>) -> Self {
        Self(keys)
    }
}

impl ValidatorSet {
    /// More votes than this no longer reach every phone within a slot.
    pub const MAX_LEN: usize = 32;

    /// Whether there is anybody, not too many, and nobody twice.
    pub fn is_valid(&self) -> bool {
        let addresses: BTreeSet<_> = self.0.iter().map(Address::from_first_key).collect();
        (1..=Self::MAX_LEN).contains(&self.0.len()) && addresses.len() == self.0.len()
    }

    pub fn keys(&self) -> &[PublicKey] {
        &self.0
    }

    pub fn addresses(&self) -> impl Iterator<Item = Address> + '_ {
        self.0.iter().map(Address::from_first_key)
    }

    pub fn key(&self, number: u16) -> Option<&PublicKey> {
        self.0.get(usize::from(number))
    }

    pub fn number_of(&self, key: &PublicKey) -> Option<u16> {
        let position = self.0.iter().position(|other| other == key)?;
        position.try_into().ok()
    }

    /// Number of votes that decide, which is more than two thirds.
    pub fn quorum(&self) -> usize {
        self.0.len() * 2 / 3 + 1
    }

    /// Number of the validator whose turn it is.
    pub fn proposer(&self, slot: u64) -> u16 {
        (slot % self.0.len() as u64) as u16
    }

    pub fn proposer_address(&self, slot: u64) -> Address {
        Address::from_first_key(&self.0[usize::from(self.proposer(slot))])
    }

    /// Identifies the set in block headers.
    pub fn root(&self) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/validators", &[&encoded])
    }
}
