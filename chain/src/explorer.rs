//! Facts about recent blocks, for explorers.

use std::collections::BTreeMap;

use anyhow::Result;
use kisi_core::{
    Action, Address, Amount, Genesis, Rules, TransactionBody,
    block::{BLOCK_OVERHEAD, Block},
    crypto::Hash,
    ledger::{intrinsic_gas, split_fees},
};

use crate::{Node, Storage};

/// The median gas price covers about this many of the newest transactions.
const PRICED: usize = 100;
const MINUTE: u64 = 60;

/// Summaries of all blocks that a node still has.
///
/// Reading a block takes much longer than reading its summary, and an explorer
/// asks for all of them again and again.
#[derive(Default)]
pub struct Explorer {
    blocks: BTreeMap<u64, BlockSummary>,
}

pub struct BlockSummary {
    pub id: Hash,
    pub slot: u64,
    pub proposer: Address,
    /// Encoded size.
    pub bytes: usize,
    pub gas_used: u64,
    pub base_fee: Amount,
    /// Everything that the senders paid on top of the values.
    pub fees: Amount,
    pub transactions: Vec<TransactionSummary>,
}

pub struct TransactionSummary {
    pub sender: Address,
    pub receiver: Option<Address>,
    /// Paid per gas, tip included.
    pub gas_price: Amount,
}

/// What a validator did in the blocks that are still there.
pub struct ValidatorSummary {
    pub address: Address,
    pub blocks: usize,
    pub transactions: usize,
    /// Its share of the fees.
    pub earned: Amount,
    /// Height of its newest block.
    pub newest: Option<u64>,
}

/// How busy the network is.
pub struct Activity {
    /// Transactions in the last `window` seconds. Leaves out the current slot,
    /// whose block may still be on its way.
    pub transactions: usize,
    pub window: u64,
    /// Most transactions in one block.
    pub peak: usize,
    /// `None` without any transactions.
    pub median_gas_price: Option<Amount>,
    /// Transactions per minute of the clock, up to the current one.
    pub minutes: Vec<usize>,
}

impl Explorer {
    /// Catches up with the node. Call this before anything else.
    pub fn update<S: Storage>(&mut self, node: &Node<S>) -> Result<()> {
        let first = node.store().first_block()?;
        self.blocks = self.blocks.split_off(&first);
        let next = self.blocks.last_key_value();
        let next = next.map_or(first, |(height, _)| height + 1);
        for height in next..=node.tip().height {
            if let Some(block) = node.store().block(height)? {
                let summary = BlockSummary::of(&block, &node.genesis().rules);
                self.blocks.insert(height, summary);
            }
        }
        Ok(())
    }

    /// Heights and summaries, oldest first.
    pub fn blocks(&self) -> &BTreeMap<u64, BlockSummary> {
        &self.blocks
    }

    /// `now` is the Unix time in seconds, and `minutes` how many to count.
    pub fn activity(&self, genesis: &Genesis, now: u64, minutes: usize) -> Activity {
        let slots = (MINUTE / genesis.rules.slot_seconds).max(1);
        let current = genesis.slot_at(now).unwrap_or(0);
        let recent = current.saturating_sub(slots)..current;
        let newest = self.blocks.values().rev();
        let transactions = newest
            .clone()
            .skip_while(|block| block.slot >= recent.end)
            .take_while(|block| recent.contains(&block.slot))
            .map(|block| block.transactions.len())
            .sum();

        let mut prices = Vec::new();
        for block in newest.clone() {
            if prices.len() >= PRICED {
                break;
            }
            prices.extend(block.transactions.iter().map(|tx| tx.gas_price));
        }
        prices.sort_unstable();

        let mut counts = vec![0; minutes];
        for block in newest {
            // A block may be one slot ahead of this device's clock
            let time = genesis.slot_time(block.slot).min(now);
            let age = now / MINUTE - time / MINUTE;
            let Some(index) = (minutes as u64).checked_sub(age + 1) else {
                break;
            };
            counts[index as usize] += block.transactions.len();
        }

        let sizes = self.blocks.values().map(|block| block.transactions.len());
        Activity {
            transactions,
            window: slots * genesis.rules.slot_seconds,
            peak: sizes.max().unwrap_or(0),
            median_gas_price: prices.get(prices.len() / 2).copied(),
            minutes: counts,
        }
    }

    /// In the order in which they take turns.
    pub fn validators(&self, genesis: &Genesis) -> Vec<ValidatorSummary> {
        let addresses = genesis.validators.iter().map(Address::from_first_key);
        let mut validators: Vec<_> = addresses
            .map(|address| ValidatorSummary {
                address,
                blocks: 0,
                transactions: 0,
                earned: Amount::ZERO,
                newest: None,
            })
            .collect();
        for (height, block) in &self.blocks {
            let proposer = validators.iter_mut().find(|v| v.address == block.proposer);
            if let Some(validator) = proposer {
                let earned = split_fees(&genesis.rules, block.fees).map(|(_, earned)| earned);
                validator.blocks += 1;
                validator.transactions += block.transactions.len();
                validator.newest = Some(*height);
                validator.earned = earned
                    .and_then(|earned| validator.earned.checked_add(earned))
                    .unwrap_or(validator.earned);
            }
        }
        validators
    }
}

impl BlockSummary {
    pub fn of(block: &Block, rules: &Rules) -> Self {
        let header = &block.header;
        let mut bytes = BLOCK_OVERHEAD;
        let mut fees = Amount::ZERO;
        let transactions = block.transactions.iter().map(|tx| {
            let len = tx.encode().len();
            bytes += len;
            let fee = paid_fee(&tx.body, header.base_fee, len, rules);
            fees = fee.and_then(|fee| fees.checked_add(fee)).unwrap_or(fees);
            TransactionSummary {
                sender: tx.body.sender,
                receiver: receiver(&tx.body),
                gas_price: gas_price(&tx.body, header.base_fee).unwrap_or(header.base_fee),
            }
        });
        let transactions = transactions.collect();
        Self {
            id: header.id(),
            slot: header.slot,
            proposer: header.proposer,
            bytes,
            gas_used: header.gas_used,
            base_fee: header.base_fee,
            fees,
            transactions,
        }
    }

    /// Whether this account sent or received anything in the block.
    pub fn involves(&self, address: Address) -> bool {
        let mut transactions = self.transactions.iter();
        transactions.any(|tx| tx.sender == address || tx.receiver == Some(address))
    }
}

/// Who gets the value, if anybody.
pub fn receiver(body: &TransactionBody) -> Option<Address> {
    match &body.action {
        Action::Call { to, .. } => Some(*to),
        Action::Create { .. } | Action::RotateKey { .. } => None,
    }
}

/// What the sender paid per gas in a block with this base fee. `None` if the
/// block could not include the transaction.
pub fn gas_price(body: &TransactionBody, base_fee: Amount) -> Option<Amount> {
    let above_base = body.max_fee_per_gas.checked_sub(base_fee)?;
    base_fee.checked_add(body.max_tip_per_gas.min(above_base))
}

/// What the sender paid on top of the value. `len` is the encoded size.
pub fn paid_fee(
    body: &TransactionBody,
    base_fee: Amount,
    len: usize,
    rules: &Rules,
) -> Option<Amount> {
    gas_price(body, base_fee)?.checked_mul(intrinsic_gas(rules, len))
}
