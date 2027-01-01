use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount, ValidatorSet,
    block::BLOCK_OVERHEAD,
    crypto::{Hash, PublicKey, tagged_hash},
    staking::{StakingRules, emitted_after},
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
    /// The first validators, in the order in which they take turns.
    pub validators: Vec<PublicKey>,
    pub balances: Vec<(Address, Amount)>,
    /// Transactions that an account has already sent on an earlier network with
    /// the same chain id. Without them, anyone could repeat those here.
    pub nonces: Vec<(Address, u64)>,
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
    #[error("there are no validators, too many, or one appears twice")]
    InvalidValidators,
    #[error("an address appears twice in the balances or nonces")]
    DuplicateAddress,
    #[error("the balances exceed the total supply")]
    TooMuchMoney,
    #[error("the rules contradict each other")]
    InvalidRules,
    #[error(
        "the upgrades are out of order, one changes the length of a slot, or sessions come before contracts"
    )]
    InvalidUpgrades,
}

impl Rules {
    fn check(&self) -> Result<(), GenesisError> {
        let valid = self.slot_seconds > 0
            && self.max_block_len as usize > BLOCK_OVERHEAD
            && self.gas_target > 0
            && self.gas_target <= self.gas_limit
            // Keeps every fee calculation far away from the limits of u128
            && self.gas_limit <= u64::from(u32::MAX)
            && self.gas_per_byte <= self.gas_limit
            && self.min_base_fee > Amount::ZERO
            && self.min_base_fee <= Amount::ONE_KISI
            && self.community_percent <= 100;
        valid.then_some(()).ok_or(GenesisError::InvalidRules)
    }
}

impl Genesis {
    fn check(&self) -> Result<(), GenesisError> {
        if !ValidatorSet::from(self.validators.clone()).is_valid() {
            return Err(GenesisError::InvalidValidators);
        }
        let funded: BTreeSet<_> = self.balances.iter().map(|(address, _)| address).collect();
        let used: BTreeSet<_> = self.nonces.iter().map(|(address, _)| address).collect();
        if funded.len() != self.balances.len() || used.len() != self.nonces.len() {
            return Err(GenesisError::DuplicateAddress);
        }
        self.supply()?;
        self.rules.check()
    }

    /// Everything that exists at the start.
    fn supply(&self) -> Result<Amount, GenesisError> {
        self.balances
            .iter()
            .try_fold(Amount::ZERO, |sum, (_, amount)| sum.checked_add(*amount))
            .filter(|sum| *sum <= Amount::TOTAL_SUPPLY)
            .ok_or(GenesisError::TooMuchMoney)
    }

    /// Identifies the network. Nodes with another hash cannot talk to each other.
    pub fn hash(&self) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/genesis", &[&encoded])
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

/// New rules from a certain slot on. Every node has to know them before that,
/// or it can no longer follow the chain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Upgrade {
    pub slot: u64,
    /// Replaces all limits and prices. The length of a slot cannot change.
    pub rules: Option<Rules>,
    /// Decides on every block whose parent is in `slot` or later.
    pub validators: Option<Vec<PublicKey>>,
    /// Allows contracts, for good. Not part of [`Rules`], since those also exist
    /// in the genesis, whose hash must not change.
    pub contracts: bool,
    /// Allows stakes, for good, or changes their limits. Validators are elected as
    /// soon as there is enough stake, and appointed ones no longer matter.
    pub staking: Option<StakingRules>,
    /// Allows batches, sponsors, sessions and random numbers, and changes the price of
    /// new data, for good. Needs contracts. See kips/kip-2.md to kip-6.md.
    pub extended: bool,
    /// Installs the contracts that every network has and makes the automatic calls, for
    /// good. Needs `extended`. See kips/kip-10.md to kip-14.md.
    pub services: bool,
    /// Stricter rules for stake, random numbers and names, for good. Needs `services`.
    /// See kips/kip-20.md.
    pub revised: bool,
}

/// Smallest gas limit of a block with [`Upgrade::services`]. The largest scheduled calls
/// would never fit into less, and they would hold up all that are due after them.
pub const SERVICES_GAS_LIMIT: u64 = 30_000_000;

/// The same for [`Upgrade::revised`]. The contract for random numbers writes down more, and
/// its largest callback has to fit into its share next to that.
pub const REVISED_GAS_LIMIT: u64 = 45_000_000;

/// Marks the version of a header with random numbers, see [`crate::block::Header`].
const EXTENDED_VERSION: u32 = 1 << 16;

/// Whether blocks with this version have random numbers, and a price for new data.
pub const fn is_extended(version: u32) -> bool {
    version & EXTENDED_VERSION != 0
}

/// The rules of a network over its whole life: where it starts, and everything
/// that was changed since.
///
/// Upgrades are not part of the hash that identifies the network, so that adding
/// one does not create another network.
#[derive(Clone, Debug)]
pub struct ChainSpec {
    genesis: Genesis,
    upgrades: Vec<Upgrade>,
    /// Money that did not exist at the start, and is paid out as rewards.
    rewards: Amount,
    /// Everybody who was ever appointed, and from which slot on. Oldest first.
    appointed: Vec<(u64, ValidatorSet)>,
    hash: Hash,
}

impl ChainSpec {
    pub fn new(genesis: Genesis, upgrades: Vec<Upgrade>) -> Result<Self, GenesisError> {
        genesis.check()?;
        let mut previous = 0;
        let mut appointed = vec![(0, ValidatorSet::from(genesis.validators.clone()))];
        for upgrade in &upgrades {
            if upgrade.slot <= previous {
                return Err(GenesisError::InvalidUpgrades);
            }
            previous = upgrade.slot;
            if let Some(rules) = &upgrade.rules {
                rules.check()?;
                if rules.slot_seconds != genesis.rules.slot_seconds {
                    return Err(GenesisError::InvalidUpgrades);
                }
            }
            if let Some(keys) = &upgrade.validators {
                let validators = ValidatorSet::from(keys.clone());
                if !validators.is_valid() {
                    return Err(GenesisError::InvalidValidators);
                }
                appointed.push((upgrade.slot, validators));
            }
            if upgrade.staking.as_ref().is_some_and(|s| !s.is_valid()) {
                return Err(GenesisError::InvalidRules);
            }
        }
        let first = |has: fn(&Upgrade) -> bool| upgrades.iter().position(has);
        let extended = first(|upgrade| upgrade.extended);
        if let Some(extended) = extended
            && first(|upgrade| upgrade.contracts).is_none_or(|contracts| contracts > extended)
        {
            return Err(GenesisError::InvalidUpgrades);
        }
        let revised = first(|upgrade| upgrade.revised);
        if let Some(services) = first(|upgrade| upgrade.services) {
            if extended.is_none_or(|extended| extended > services) {
                return Err(GenesisError::InvalidUpgrades);
            }
            let mut rules = &genesis.rules;
            for (index, upgrade) in upgrades.iter().enumerate() {
                rules = upgrade.rules.as_ref().unwrap_or(rules);
                let least = match revised {
                    Some(revised) if index >= revised => REVISED_GAS_LIMIT,
                    _ => SERVICES_GAS_LIMIT,
                };
                if index >= services && rules.gas_limit < least {
                    return Err(GenesisError::InvalidRules);
                }
            }
        }
        if let Some(revised) = revised
            && first(|upgrade| upgrade.services).is_none_or(|services| services > revised)
        {
            return Err(GenesisError::InvalidUpgrades);
        }
        let rewards = Amount::TOTAL_SUPPLY.checked_sub(genesis.supply()?);
        let hash = genesis.hash();
        Ok(Self {
            genesis,
            upgrades,
            rewards: rewards.ok_or(GenesisError::TooMuchMoney)?,
            appointed,
            hash,
        })
    }

    pub fn genesis(&self) -> &Genesis {
        &self.genesis
    }

    pub fn upgrades(&self) -> &[Upgrade] {
        &self.upgrades
    }

    /// Hash of the genesis, which identifies the network.
    pub fn hash(&self) -> Hash {
        self.hash
    }

    /// Upgrades that apply in `slot`, newest first.
    fn active(&self, slot: u64) -> impl Iterator<Item = &Upgrade> {
        let upgrades = self.upgrades.iter().rev();
        upgrades.skip_while(move |upgrade| upgrade.slot > slot)
    }

    pub fn rules_at(&self, slot: u64) -> &Rules {
        let changed = self.active(slot).find_map(|upgrade| upgrade.rules.as_ref());
        changed.unwrap_or(&self.genesis.rules)
    }

    /// The first slot with contracts, if one is planned.
    pub fn contracts_from(&self) -> Option<u64> {
        let first = self.upgrades.iter().find(|upgrade| upgrade.contracts);
        first.map(|upgrade| upgrade.slot)
    }

    /// Whether transactions in `slot` can create and call contracts.
    pub fn contracts_at(&self, slot: u64) -> bool {
        self.active(slot).any(|upgrade| upgrade.contracts)
    }

    /// The first slot with stakes, if one is planned.
    pub fn staking_from(&self) -> Option<u64> {
        let first = self
            .upgrades
            .iter()
            .find(|upgrade| upgrade.staking.is_some());
        first.map(|upgrade| upgrade.slot)
    }

    /// `None` as long as there are no stakes.
    pub fn staking_at(&self, slot: u64) -> Option<&StakingRules> {
        self.active(slot)
            .find_map(|upgrade| upgrade.staking.as_ref())
    }

    /// Sum of all rewards until `slot`, if the first one began to grow in `start`.
    pub fn emitted_at(&self, slot: u64, start: u64) -> Amount {
        let slots = slot.saturating_sub(start);
        let seconds = slots.saturating_mul(self.genesis.rules.slot_seconds);
        emitted_after(seconds, self.rewards)
    }

    /// The first slot with batches, sessions and random numbers, if one is planned.
    pub fn extended_from(&self) -> Option<u64> {
        let first = self.upgrades.iter().find(|upgrade| upgrade.extended);
        first.map(|upgrade| upgrade.slot)
    }

    /// Whether transactions in `slot` can be batches, or belong to a session.
    pub fn extended_at(&self, slot: u64) -> bool {
        self.active(slot).any(|upgrade| upgrade.extended)
    }

    /// The first slot with the contracts of the services, if one is planned.
    pub fn services_from(&self) -> Option<u64> {
        let first = self.upgrades.iter().find(|upgrade| upgrade.services);
        first.map(|upgrade| upgrade.slot)
    }

    /// Whether blocks in `slot` make automatic calls.
    pub fn services_at(&self, slot: u64) -> bool {
        self.active(slot).any(|upgrade| upgrade.services)
    }

    /// The first slot with the rules of KIP-20, if one is planned.
    pub fn revised_from(&self) -> Option<u64> {
        let first = self.upgrades.iter().find(|upgrade| upgrade.revised);
        first.map(|upgrade| upgrade.slot)
    }

    /// Whether the rules of KIP-20 apply in `slot`.
    pub fn revised_at(&self, slot: u64) -> bool {
        self.active(slot).any(|upgrade| upgrade.revised)
    }

    /// Version of the rules in `slot`, which every header names.
    pub fn version_at(&self, slot: u64) -> u32 {
        let version = 1 + self.active(slot).count() as u32;
        if self.extended_at(slot) {
            version | EXTENDED_VERSION
        } else {
            version
        }
    }

    /// The appointed validators that decide on the block after one in `parent_slot`,
    /// unless there are elected ones by then.
    ///
    /// Depends on the parent, because the set must not change while a block is
    /// being decided. Two overlapping sets could otherwise choose two blocks.
    pub fn appointed_after(&self, parent_slot: u64) -> &ValidatorSet {
        let sets = self.appointed.iter().rev();
        let mut started = sets.skip_while(|(slot, _)| *slot > parent_slot);
        &started.next().expect("the genesis starts with slot 0").1
    }

    /// The appointed set with this [`ValidatorSet::root`].
    pub fn appointed_with_root(&self, root: &Hash) -> Option<&ValidatorSet> {
        let mut sets = self.appointed.iter().map(|(_, validators)| validators);
        sets.find(|validators| validators.root() == *root)
    }

    /// Like [`ChainSpec::appointed_with_root`], but only if this set decides on the
    /// block after one in `parent_slot`, or is going to later.
    pub fn appointed_from_with_root(&self, parent_slot: u64, root: &Hash) -> Option<&ValidatorSet> {
        let current = self
            .appointed
            .iter()
            .rposition(|(slot, _)| *slot <= parent_slot);
        let mut sets = self.appointed.iter().skip(current.unwrap_or(0));
        sets.find_map(|(_, validators)| (validators.root() == *root).then_some(validators))
    }

    /// Tells nodes with different rules apart. Upgrades that still lie in the
    /// future do not count, so that nodes can be updated one after the other.
    pub fn fingerprint(&self, slot: u64) -> Hash {
        let active = &self.upgrades[..self.active(slot).count()];
        let encode = |upgrade: &Upgrade| {
            let known = (&upgrade.rules, &upgrade.validators, upgrade.contracts);
            borsh::to_vec(&(upgrade.slot, known)).expect("writing to a Vec cannot fail")
        };
        let count = (active.len() as u32).to_le_bytes();
        let encoded = active.iter().map(encode).collect::<Vec<_>>().concat();
        let hash = tagged_hash("KISI-v1/upgrades", &[&count, &encoded]);

        // Programs from before the stakes know only the hash above. They must still
        // recognize this one until the first upgrade with stakes
        let staking: Vec<_> = active
            .iter()
            .filter_map(|upgrade| Some((upgrade.slot, upgrade.staking.as_ref()?)))
            .collect();
        let hash = if staking.is_empty() {
            hash
        } else {
            let encoded = borsh::to_vec(&staking).expect("writing to a Vec cannot fail");
            tagged_hash("KISI-v1/staking-upgrades", &[&hash, &encoded])
        };

        // The same again for the next steps
        let add = |hash: Hash, tag: &str, from: Option<u64>| match from.filter(|from| *from <= slot)
        {
            None => hash,
            Some(from) => tagged_hash(tag, &[&hash, &from.to_le_bytes()]),
        };
        let hash = add(hash, "KISI-v1/extended-upgrades", self.extended_from());
        let hash = add(hash, "KISI-v1/services-upgrades", self.services_from());
        add(hash, "KISI-v1/revised-upgrades", self.revised_from())
    }
}
