//! `genesis.json`, which every node of a network shares, and the list of upgrades.

use std::collections::BTreeMap;

use anyhow::{Result, anyhow};
use kisi_core::{
    Address, Amount, Genesis, Rules, Upgrade, crypto::PublicKey, staking::StakingRules,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GenesisFile {
    chain_id: u64,
    /// Unix time in seconds.
    start_time: u64,
    rules: RulesFile,
    community_pool: String,
    /// Encoded public keys as hexadecimal.
    validators: Vec<String>,
    /// Amounts in KISI, as strings: JSON numbers would lose digits.
    balances: BTreeMap<String, String>,
    /// Transactions that accounts have sent on an earlier network.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    nonces: BTreeMap<String, u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpgradeFile {
    slot: u64,
    rules: Option<RulesFile>,
    validators: Option<Vec<String>>,
    #[serde(default)]
    contracts: bool,
    staking: Option<StakingFile>,
    #[serde(default)]
    extended: bool,
    #[serde(default)]
    services: bool,
    #[serde(default)]
    revised: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StakingFile {
    period_slots: u64,
    max_validators: u16,
    min_stake: String,
    unbonding_periods: u64,
    min_total_stake: String,
    min_validators: u16,
    faucet: Option<FaucetFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FaucetFile {
    address: String,
    /// Filled up to this balance in every period.
    balance: String,
}

impl StakingFile {
    fn parse(self) -> Result<StakingRules> {
        let faucet =
            |file: FaucetFile| -> Result<_> { Ok((file.address.parse()?, file.balance.parse()?)) };
        Ok(StakingRules {
            period_slots: self.period_slots,
            max_validators: self.max_validators,
            min_stake: self.min_stake.parse()?,
            unbonding_periods: self.unbonding_periods,
            min_total_stake: self.min_total_stake.parse()?,
            min_validators: self.min_validators,
            faucet: self.faucet.map(faucet).transpose()?,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    slot_seconds: u64,
    max_block_len: u32,
    gas_limit: u64,
    gas_target: u64,
    gas_per_byte: u64,
    min_base_fee: String,
    community_percent: u8,
}

impl From<&Rules> for RulesFile {
    fn from(rules: &Rules) -> Self {
        Self {
            slot_seconds: rules.slot_seconds,
            max_block_len: rules.max_block_len,
            gas_limit: rules.gas_limit,
            gas_target: rules.gas_target,
            gas_per_byte: rules.gas_per_byte,
            min_base_fee: rules.min_base_fee.to_string(),
            community_percent: rules.community_percent,
        }
    }
}

impl RulesFile {
    fn parse(self) -> Result<Rules> {
        Ok(Rules {
            slot_seconds: self.slot_seconds,
            max_block_len: self.max_block_len,
            gas_limit: self.gas_limit,
            gas_target: self.gas_target,
            gas_per_byte: self.gas_per_byte,
            min_base_fee: self.min_base_fee.parse()?,
            community_percent: self.community_percent,
        })
    }
}

/// A validator's key as text. The node of a validator prints it, and whoever
/// creates the network collects them.
pub fn key_to_text(key: &PublicKey) -> String {
    crate::hex(&borsh::to_vec(key).expect("writing to a Vec cannot fail"))
}

pub fn key_from_text(text: &str) -> Result<PublicKey> {
    let bytes = crate::unhex_vec(text).ok_or_else(|| anyhow!("not hexadecimal"))?;
    Ok(borsh::from_slice(&bytes)?)
}

fn parse_validators(keys: &[String]) -> Result<Vec<PublicKey>> {
    let keys = keys.iter().map(|key| key_from_text(key));
    keys.collect()
}

pub fn to_json(genesis: &Genesis) -> Result<String> {
    let balances = genesis.balances.iter();
    let nonces = genesis.nonces.iter();
    let file = GenesisFile {
        chain_id: genesis.chain_id,
        start_time: genesis.start_time,
        rules: (&genesis.rules).into(),
        community_pool: genesis.community_pool.to_string(),
        validators: genesis.validators.iter().map(key_to_text).collect(),
        balances: balances
            .map(|(address, amount)| (address.to_string(), amount.to_string()))
            .collect(),
        nonces: nonces
            .map(|(address, nonce)| (address.to_string(), *nonce))
            .collect(),
    };
    Ok(serde_json::to_string_pretty(&file)? + "\n")
}

/// Only reads the file. [`kisi_core::ChainSpec::new`] checks what it says.
pub fn parse(json: &str) -> Result<Genesis> {
    let file: GenesisFile = serde_json::from_str(json)?;
    let address = |text: &str| -> Result<Address> { Ok(text.parse()?) };
    // Sorted by address, so that the order in the file does not affect the hash
    let balances: BTreeMap<Address, Amount> = file
        .balances
        .iter()
        .map(|(to, value)| Ok((address(to)?, value.parse()?)))
        .collect::<Result<_>>()?;
    let nonces: BTreeMap<Address, u64> = file
        .nonces
        .iter()
        .map(|(sender, nonce)| Ok((address(sender)?, *nonce)))
        .collect::<Result<_>>()?;
    Ok(Genesis {
        chain_id: file.chain_id,
        start_time: file.start_time,
        rules: file.rules.parse()?,
        community_pool: address(&file.community_pool)?,
        validators: parse_validators(&file.validators)?,
        balances: balances.into_iter().collect(),
        nonces: nonces.into_iter().collect(),
    })
}

/// Reads a list of upgrades, oldest first.
pub fn parse_upgrades(json: &str) -> Result<Vec<Upgrade>> {
    let files: Vec<UpgradeFile> = serde_json::from_str(json)?;
    let upgrades = files.into_iter().map(|file| {
        let validators = file.validators.as_deref().map(parse_validators);
        Ok(Upgrade {
            slot: file.slot,
            rules: file.rules.map(RulesFile::parse).transpose()?,
            validators: validators.transpose()?,
            contracts: file.contracts,
            staking: file.staking.map(StakingFile::parse).transpose()?,
            extended: file.extended,
            services: file.services,
            revised: file.revised,
        })
    });
    upgrades.collect()
}
