//! Facts about recent blocks, for explorers.

use std::collections::BTreeMap;

use anyhow::Result;
use kisi_core::{
    Action, Address, Amount, Genesis, MULTI_SEND, Rules, TransactionBody, ValidatorSet,
    block::{Block, Header, block_overhead},
    crypto::Hash,
    evm::{Outcome, keccak},
    ledger::{Automatic, split_fees},
    session::SessionAction,
    staking::StakeAction,
};

use crate::{Node, Storage, TokenTransfer, token::address_in};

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
    /// Everything that the senders paid on top of the values, and what the automatic
    /// calls have paid.
    pub fees: Amount,
    pub transactions: Vec<TransactionSummary>,
    /// Validators whose signatures arrived with the block. Empty if the node
    /// learned that it is final from a later block.
    pub signers: Vec<Address>,
    /// Share of the fees for the proposer.
    pub earned: Amount,
}

pub struct TransactionSummary {
    pub sender: Address,
    /// Who got the value, or the new contract.
    pub receiver: Option<Address>,
    pub success: bool,
    /// Who else got something, or paid with a token.
    pub others: Vec<Address>,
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
    /// Height of the newest block that it built or signed.
    pub last_seen: Option<u64>,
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
                let rules = node.spec().rules_at(block.header.slot);
                let automatic = node.automatic(height)?;
                let mut summary =
                    BlockSummary::of(&block, &node.outcomes(&block)?, automatic.as_ref(), rules);
                summary.signers = signers(node, &block.header)?;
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
            let paid = block.transactions.iter().map(|tx| tx.gas_price);
            prices.extend(paid.filter(|price| *price > Amount::ZERO));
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
    pub fn validators(&self, validators: &ValidatorSet) -> Vec<ValidatorSummary> {
        let mut validators: Vec<_> = validators
            .addresses()
            .map(|address| ValidatorSummary {
                address,
                blocks: 0,
                transactions: 0,
                earned: Amount::ZERO,
                newest: None,
                last_seen: None,
            })
            .collect();
        for (height, block) in &self.blocks {
            for validator in &mut validators {
                let proposed = validator.address == block.proposer;
                if proposed || block.signers.contains(&validator.address) {
                    validator.last_seen = Some(*height);
                }
                if proposed {
                    validator.blocks += 1;
                    validator.transactions += block.transactions.len();
                    validator.newest = Some(*height);
                    let earned = validator.earned.checked_add(block.earned);
                    validator.earned = earned.unwrap_or(validator.earned);
                }
            }
        }
        validators
    }
}

/// Addresses of the validators whose signatures arrived with this block.
pub fn signers<S: Storage>(node: &Node<S>, header: &Header) -> Result<Vec<Address>> {
    let numbers = node.store().signers(header.height)?.unwrap_or_default();
    let electorate = node.electorate(header)?;
    let members = numbers
        .iter()
        .filter_map(|number| electorate.get(usize::from(*number)));
    Ok(members.map(|(address, _)| *address).collect())
}

impl BlockSummary {
    /// Leaves out the signers, which are not part of the block.
    pub fn of(
        block: &Block,
        outcomes: &[Outcome],
        automatic: Option<&Automatic>,
        rules: &Rules,
    ) -> Self {
        let header = &block.header;
        let mut bytes = block_overhead(header.version);
        let mut fees = automatic.map_or(Amount::ZERO, Automatic::paid);
        let transactions = block
            .transactions
            .iter()
            .zip(outcomes)
            .map(|(tx, outcome)| {
                bytes += tx.encode().len();
                let fee = paid_fee(&tx.body, header.base_fee, outcome.receipt.gas_used);
                fees = fee.and_then(|fee| fees.checked_add(fee)).unwrap_or(fees);
                TransactionSummary {
                    sender: tx.body.sender,
                    receiver: receiver(&tx.body).or(outcome.created),
                    success: outcome.receipt.success,
                    others: (outcome.receipt.logs.iter())
                        .filter_map(TokenTransfer::read)
                        .flat_map(|transfer| [transfer.from, transfer.to])
                        .chain(helpers(&tx.body))
                        .chain(dispersed_to(&tx.body))
                        .collect(),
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
            earned: split_fees(rules, fees).map_or(Amount::ZERO, |(_, earned)| earned),
            fees,
            transactions,
            signers: Vec::new(),
        }
    }

    /// Whether this account sent or received anything in the block.
    pub fn involves(&self, address: Address) -> bool {
        let mut transactions = self.transactions.iter();
        transactions.any(|tx| {
            tx.sender == address || tx.receiver == Some(address) || tx.others.contains(&address)
        })
    }
}

/// Who gets the value, if anybody.
pub fn receiver(body: &TransactionBody) -> Option<Address> {
    match &body.action {
        Action::Call { to, .. } => Some(*to),
        // Only if all steps have the same one
        Action::Batch { steps } | Action::Sponsored { steps, .. } => {
            let first = steps.first()?.to;
            steps.iter().all(|step| step.to == first).then_some(first)
        }
        Action::Create { .. } | Action::RotateKey { .. } | Action::Session(_) => None,
        Action::Stake(action) => match action {
            StakeAction::Delegate { targets } => match targets.as_slice() {
                [(validator, _)] => Some(*validator),
                _ => None,
            },
            StakeAction::Undelegate { validator, .. } => Some(*validator),
            StakeAction::Report(proof) => Some(proof.validator),
            StakeAction::Register { .. }
            | StakeAction::Withdraw
            | StakeAction::CheckIn
            | StakeAction::CheckInWithLink { .. } => None,
        },
    }
}

/// Who takes part in a batch besides its sender.
pub fn helpers(body: &TransactionBody) -> impl Iterator<Item = Address> {
    let steps = body.action.steps().unwrap_or_default();
    steps
        .iter()
        .map(|step| step.to)
        .chain(body.action.sponsor())
}

/// What a call of MultiSend pays, see kips/kip-13.md.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispersal {
    /// Missing for KISI.
    pub token: Option<Address>,
    /// Who gets how much, in the smallest unit.
    pub payments: Vec<(Address, Hash)>,
}

/// The payment to many that a transaction makes, from its input, which anybody can
/// write. `None` if there is none, or if the input is not as the contract expects it.
pub fn dispersal(body: &TransactionBody) -> Option<Dispersal> {
    match &body.action {
        Action::Call { to, input, .. } if *to == MULTI_SEND => read_dispersal(input),
        action => {
            let steps = action.steps()?.iter();
            steps
                .filter(|step| step.to == MULTI_SEND)
                .find_map(|step| read_dispersal(&step.input))
        }
    }
}

fn dispersed_to(body: &TransactionBody) -> impl Iterator<Item = Address> {
    let payments = dispersal(body).map(|dispersal| dispersal.payments);
    payments.into_iter().flatten().map(|(to, _)| to)
}

fn read_dispersal(input: &[u8]) -> Option<Dispersal> {
    let (selector, arguments) = input.split_first_chunk::<4>()?;
    let is = |signature: &str| *selector == keccak(signature.as_bytes())[..4];
    let word = |at: usize| -> Option<Hash> {
        let end = at.checked_add(32)?;
        arguments.get(at..end)?.try_into().ok()
    };
    // Offsets and lengths that fit into the input fit into four bytes
    let number = |at: usize| -> Option<usize> {
        let word = word(at)?;
        let (high, low) = word.split_last_chunk::<4>()?;
        let fits = high.iter().all(|byte| *byte == 0);
        fits.then(|| u32::from_be_bytes(*low) as usize)
    };
    let (token, lists) = if is("disperseEther(address[],uint256[])") {
        (None, 0)
    } else if is("disperseToken(address,address[],uint256[])")
        || is("disperseTokenSimple(address,address[],uint256[])")
    {
        (Some(address_in(&word(0)?)?), 32)
    } else {
        return None;
    };
    let (recipients, values) = (number(lists)?, number(lists + 32)?);
    let count = number(recipients)?;
    if number(values)? != count {
        return None;
    }
    let payments = (1..=count).map(|i| {
        let at = |list: usize| i.checked_mul(32)?.checked_add(list);
        Some((address_in(&word(at(recipients)?)?)?, word(at(values)?)?))
    });
    let payments = payments.collect::<Option<Vec<_>>>()?;
    Some(Dispersal { token, payments })
}

/// Short name for what a transaction does.
pub fn kind(body: &TransactionBody) -> &'static str {
    match &body.action {
        Action::Call { input, .. } if input.is_empty() => "transfer",
        Action::Call { .. } => "call",
        Action::Create { .. } => "create",
        Action::RotateKey { .. } => "rotate_key",
        Action::Batch { .. } => "batch",
        Action::Sponsored { .. } => "sponsored",
        Action::Session(SessionAction::Open { .. }) => "open_session",
        Action::Session(SessionAction::Close { .. }) => "close_session",
        Action::Stake(action) => match action {
            StakeAction::Register { .. } => "register",
            StakeAction::Delegate { .. } => "delegate",
            StakeAction::Undelegate { .. } => "undelegate",
            StakeAction::Withdraw => "withdraw",
            StakeAction::CheckIn | StakeAction::CheckInWithLink { .. } => "check_in",
            StakeAction::Report(_) => "report",
        },
    }
}

/// What the sender paid per gas in a block with this base fee. `None` if the
/// block could not include the transaction.
pub fn gas_price(body: &TransactionBody, base_fee: Amount) -> Option<Amount> {
    if body.action.is_free() {
        return Some(Amount::ZERO);
    }
    let above_base = body.max_fee_per_gas.checked_sub(base_fee)?;
    base_fee.checked_add(body.max_tip_per_gas.min(above_base))
}

/// What the sender paid on top of the value, or its sponsor.
pub fn paid_fee(body: &TransactionBody, base_fee: Amount, gas_used: u64) -> Option<Amount> {
    gas_price(body, base_fee)?.checked_mul(gas_used)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn word(number: u64) -> Hash {
        let mut word = Hash::default();
        word[24..].copy_from_slice(&number.to_be_bytes());
        word
    }

    fn input(signature: &str, words: &[Hash]) -> Vec<u8> {
        let mut input = keccak(signature.as_bytes())[..4].to_vec();
        words.iter().for_each(|word| input.extend(word));
        input
    }

    /// Anybody can write any input, and every wallet reads it.
    #[test]
    fn reads_payments_to_many_and_nothing_else() {
        let ether = "disperseEther(address[],uint256[])";
        let good = [word(64), word(128), word(1), word(7), word(1), word(5)];
        let read = read_dispersal(&input(ether, &good)).unwrap();
        let mut to = [0; 20];
        to[19] = 7;
        assert_eq!(read.token, None);
        assert_eq!(read.payments, [(Address::from_bytes(to), word(5))]);

        let token = "disperseToken(address,address[],uint256[])";
        let words = [word(9), word(96), word(128), word(0), word(0)];
        let read = read_dispersal(&input(token, &words)).unwrap();
        assert!(read.token.is_some() && read.payments.is_empty());

        let huge = [0xff; 32];
        for broken in [
            // Other lengths, offsets that lead nowhere, and an address that is none
            [word(64), word(128), word(1), word(7), word(2), word(5)],
            [huge, word(128), word(1), word(7), word(1), word(5)],
            [
                word(64),
                word(u64::from(u32::MAX)),
                word(1),
                word(7),
                word(1),
                word(5),
            ],
            [
                word(64),
                word(128),
                word(u64::from(u32::MAX)),
                word(7),
                word(1),
                word(5),
            ],
            [word(64), word(128), word(1), huge, word(1), word(5)],
        ] {
            assert_eq!(read_dispersal(&input(ether, &broken)), None, "{broken:?}");
        }
        assert_eq!(
            read_dispersal(&input("transfer(address,uint256)", &good)),
            None
        );
        assert_eq!(read_dispersal(&[1, 2]), None);
    }
}
