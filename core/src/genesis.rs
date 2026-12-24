use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount,
    block::BLOCK_OVERHEAD,
    crypto::{Hash, PublicKey, tagged_hash},
};

/// Everything the nodes of one network must agree on before the first block.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Genesis {
    pub chain_id: u64,
    /// Unix time of slot 0, in seconds.
    pub start_time: u64,
    pub rules: Rules,
    /// Receives a share of all fees.
    pub community_pool: Address,
    /// Take turns to propose blocks. Phase 4 replaces this with a weighted
    /// schedule.
    pub validators: Vec<PublicKey>,
    pub balances: Vec<(Address, Amount)>,
}

/// Limits and prices. See section 4 of docs/PLAN.md.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Rules {
    pub slot_seconds: u64,
    /// Largest encoded block, signatures included.
    pub max_block_len: u32,
    pub gas_limit: u64,
    /// Blocks above this raise the base fee, blocks below it lower the base fee.
    pub gas_target: u64,
    /// Price of the bytes of a transaction. Should be `gas_limit / max_block_len`,
    /// so that a block that is full by size is also full by gas. Without it, fees
    /// would fall while transfers fill every block.
    pub gas_per_byte: u64,
    /// The base fee starts here and never goes lower.
    pub min_base_fee: Amount,
    /// Share of all fees for the community pool. The proposer gets the rest.
    pub community_percent: u8,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            slot_seconds: 6,
            max_block_len: 100_000,
            gas_limit: 30_000_000,
            gas_target: 15_000_000,
            gas_per_byte: 300,
            min_base_fee: Amount::from_units(1_000_000_000),
            community_percent: 30,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GenesisError {
    #[error("there are no validators")]
    NoValidators,
    #[error("an address appears twice in the balances")]
    DuplicateBalance,
    #[error("the balances exceed the total supply")]
    TooMuchMoney,
    #[error("the rules contradict each other")]
    InvalidRules,
}

impl Genesis {
    pub fn check(&self) -> Result<(), GenesisError> {
        if self.validators.is_empty() {
            return Err(GenesisError::NoValidators);
        }
        let addresses: BTreeSet<_> = self.balances.iter().map(|(address, _)| address).collect();
        if addresses.len() != self.balances.len() {
            return Err(GenesisError::DuplicateBalance);
        }
        self.balances
            .iter()
            .try_fold(Amount::ZERO, |sum, (_, amount)| sum.checked_add(*amount))
            .filter(|sum| *sum <= Amount::TOTAL_SUPPLY)
            .ok_or(GenesisError::TooMuchMoney)?;

        let rules = &self.rules;
        let valid = rules.slot_seconds > 0
            && rules.max_block_len as usize > BLOCK_OVERHEAD
            && rules.gas_target > 0
            && rules.gas_target <= rules.gas_limit
            // Keeps every fee calculation far away from the limits of u128
            && rules.gas_limit <= u64::from(u32::MAX)
            && rules.gas_per_byte <= rules.gas_limit
            && rules.min_base_fee > Amount::ZERO
            && rules.min_base_fee <= Amount::ONE_KISI
            && rules.community_percent <= 100;
        valid.then_some(()).ok_or(GenesisError::InvalidRules)
    }

    /// Identifies the network. Nodes with another hash cannot talk to each other.
    pub fn hash(&self) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/genesis", &[&encoded])
    }

    /// The validator whose turn it is.
    pub fn proposer(&self, slot: u64) -> &PublicKey {
        let count = self.validators.len() as u64;
        &self.validators[(slot % count) as usize]
    }

    /// Unix time at which `slot` starts, in seconds.
    pub fn slot_time(&self, slot: u64) -> u64 {
        self.start_time
            .saturating_add(slot.saturating_mul(self.rules.slot_seconds))
    }

    /// The slot at a Unix time in seconds, or `None` before the network starts.
    pub fn slot_at(&self, unix_time: u64) -> Option<u64> {
        let elapsed = unix_time.checked_sub(self.start_time)?;
        Some(elapsed / self.rules.slot_seconds)
    }
}
