//! Moves the accounts of one network to the next one.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use kisi_chain::{Storage, explorer::receiver};
use kisi_core::{Address, Amount, ledger::Ledger};
use kisinode::Node;
use serde::{Deserialize, Serialize};

use super::serve;

/// Accounts as they appear in `genesis.json`.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accounts {
    balances: BTreeMap<String, String>,
    nonces: BTreeMap<String, u64>,
}

impl Accounts {
    pub fn read(path: &Path) -> Result<Self> {
        let json = std::fs::read_to_string(path)
            .with_context(|| format!("tidak bisa membaca {}", path.display()))?;
        serde_json::from_str(&json).with_context(|| format!("isi {} salah", path.display()))
    }

    pub fn balances(&self) -> Result<Vec<(Address, Amount)>> {
        let balances = self.balances.iter();
        balances
            .map(|(address, amount)| Ok((address.parse()?, amount.parse()?)))
            .collect()
    }

    pub fn nonces(&self) -> Result<Vec<(Address, u64)>> {
        let nonces = self.nonces.iter();
        nonces
            .map(|(address, nonce)| Ok((address.parse()?, *nonce)))
            .collect()
    }
}

pub fn run(dir: &Path) -> Result<()> {
    let accounts = collect(&serve::open(dir)?)?;
    println!("{}", serde_json::to_string_pretty(&accounts)?);
    Ok(())
}

/// The state only contains hashes of addresses, so the addresses themselves come
/// from the genesis and from every block.
fn collect(node: &Node) -> Result<Accounts> {
    let genesis = node.genesis();
    let mut addresses = BTreeSet::from([genesis.community_pool]);
    addresses.extend(genesis.balances.iter().map(|(address, _)| *address));
    addresses.extend(genesis.nonces.iter().map(|(address, _)| *address));
    for height in 1..=node.tip().height {
        let block = node.store().block(height)?;
        let block = block.with_context(|| format!("blok {height} tidak lengkap"))?;
        addresses.insert(block.header.proposer);
        for tx in &block.transactions {
            addresses.insert(tx.body.sender);
            addresses.extend(receiver(&tx.body));
        }
    }

    let ledger = Ledger::at(node.tip(), node.store());
    let mut accounts = Accounts::default();
    let mut total = Amount::ZERO;
    for address in addresses {
        let account = ledger.account(address)?;
        let key = ledger.public_key(address)?;
        ensure!(
            key.is_none_or(|key| Address::from_first_key(&key) == address),
            "{address} sudah mengganti kuncinya, dan itu belum bisa dipindah"
        );
        if account.balance > Amount::ZERO {
            let balance = account.balance.to_string();
            accounts.balances.insert(address.to_string(), balance);
        }
        if account.nonce > 0 {
            accounts.nonces.insert(address.to_string(), account.nonce);
        }
        total = total
            .checked_add(account.balance)
            .context("terlalu banyak")?;
    }
    // Nothing creates or destroys coins yet, so a difference means that an account
    // is missing
    let mut before = genesis.balances.iter().map(|(_, amount)| *amount);
    let before = before.try_fold(Amount::ZERO, |sum, amount| sum.checked_add(amount));
    ensure!(
        before == Some(total),
        "jumlah semua saldo {total} KISI, tidak sama dengan jumlah di awal"
    );
    Ok(accounts)
}
