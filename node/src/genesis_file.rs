//! `genesis.json`, which every node of a network shares.

use std::{collections::BTreeMap, path::Path};

use anyhow::{Context, Result, anyhow};
use kisi_core::{Address, Amount, Genesis, Rules, crypto::PublicKey};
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

pub fn read(path: &Path) -> Result<Genesis> {
    let json = std::fs::read_to_string(path)
        .with_context(|| format!("tidak bisa membaca {}", path.display()))?;
    let genesis = parse(&json).with_context(|| format!("isi {} salah", path.display()))?;
    genesis.check()?;
    Ok(genesis)
}

pub fn write(path: &Path, genesis: &Genesis) -> Result<()> {
    let rules = &genesis.rules;
    let file = GenesisFile {
        chain_id: genesis.chain_id,
        start_time: genesis.start_time,
        rules: RulesFile {
            slot_seconds: rules.slot_seconds,
            max_block_len: rules.max_block_len,
            gas_limit: rules.gas_limit,
            gas_target: rules.gas_target,
            gas_per_byte: rules.gas_per_byte,
            min_base_fee: rules.min_base_fee.to_string(),
            community_percent: rules.community_percent,
        },
        community_pool: genesis.community_pool.to_string(),
        validators: genesis
            .validators
            .iter()
            .map(|key| Ok(crate::hex(&borsh::to_vec(key)?)))
            .collect::<Result<_>>()?,
        balances: genesis
            .balances
            .iter()
            .map(|(address, amount)| (address.to_string(), amount.to_string()))
            .collect(),
    };
    let json = serde_json::to_string_pretty(&file)? + "\n";
    std::fs::write(path, json).with_context(|| format!("tidak bisa menulis {}", path.display()))
}

fn parse(json: &str) -> Result<Genesis> {
    let file: GenesisFile = serde_json::from_str(json)?;
    let address = |text: &str| -> Result<Address> { Ok(text.parse()?) };
    let amount = |text: &str| -> Result<Amount> { Ok(text.parse()?) };
    let key = |text: &String| -> Result<PublicKey> {
        let bytes = crate::unhex_vec(text).ok_or_else(|| anyhow!("not hexadecimal"))?;
        Ok(borsh::from_slice(&bytes)?)
    };
    // Sorted by address, so that the order in the file does not affect the hash
    let balances: BTreeMap<Address, Amount> = file
        .balances
        .iter()
        .map(|(to, value)| Ok((address(to)?, amount(value)?)))
        .collect::<Result<_>>()?;
    Ok(Genesis {
        chain_id: file.chain_id,
        start_time: file.start_time,
        rules: Rules {
            slot_seconds: file.rules.slot_seconds,
            max_block_len: file.rules.max_block_len,
            gas_limit: file.rules.gas_limit,
            gas_target: file.rules.gas_target,
            gas_per_byte: file.rules.gas_per_byte,
            min_base_fee: amount(&file.rules.min_base_fee)?,
            community_percent: file.rules.community_percent,
        },
        community_pool: address(&file.community_pool)?,
        validators: file.validators.iter().map(key).collect::<Result<_>>()?,
        balances: balances.into_iter().collect(),
    })
}
