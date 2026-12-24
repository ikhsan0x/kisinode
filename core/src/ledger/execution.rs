use std::collections::BTreeMap;

use super::{BlockError, encode_account, fees::intrinsic_gas, next_base_fee, overflow};
use crate::{
    Action, Address, Amount, Genesis, Transaction, TransactionError,
    block::{BLOCK_OVERHEAD, Header, transactions_root, witness_root},
    crypto::{Hash, PublicKey},
    state::{Account, State, StateKey, StateStore, StateUpdate},
};

/// Why a transaction can never be part of the block at hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidTransaction {
    #[error(transparent)]
    Malformed(#[from] TransactionError),
    #[error("the nonce was already used, the next one is {expected}")]
    NonceTooLow { expected: u64 },
    #[error("an earlier transaction is missing, the next nonce is {expected}")]
    NonceTooHigh { expected: u64 },
    #[error("the balance does not cover the amount and the highest possible fee")]
    InsufficientBalance,
    #[error("the gas limit is too low, at least {required} is needed")]
    GasLimitTooLow { required: u64 },
    #[error("the fee is below the current base fee")]
    FeeTooLow,
    #[error("contracts are not supported yet")]
    ContractsNotSupported,
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Invalid(#[from] InvalidTransaction),
    /// Valid, but there is no room left. May go into a later block.
    #[error("the block is full")]
    BlockFull,
    #[error(transparent)]
    Storage(#[from] anyhow::Error),
}

/// Read access to the balances after one block.
pub struct Ledger<'a, S>(State<'a, S>);

impl<'a, S: StateStore> Ledger<'a, S> {
    pub fn at(header: &Header, store: &'a S) -> Self {
        Self(State::new(store, header.height))
    }

    pub fn account(&self, address: Address) -> anyhow::Result<Account> {
        self.0.account(address)
    }

    /// Root of the stored state. Differs from the header if the storage lost data.
    pub fn state_root(&self) -> anyhow::Result<Hash> {
        self.0.root()
    }

    /// Current key of an account, or `None` if it never sent a transaction.
    pub fn public_key(&self, address: Address) -> anyhow::Result<Option<PublicKey>> {
        self.0.public_key(address)
    }
}

/// Runs the transactions of one block on top of its parent.
pub(super) struct Execution<'a, S> {
    genesis: &'a Genesis,
    parent: &'a Header,
    state: State<'a, S>,
    slot: u64,
    proposer: Address,
    base_fee: Amount,
    /// Accounts and keys touched so far, which hide the ones in `state`.
    accounts: BTreeMap<Address, Account>,
    keys: BTreeMap<Address, PublicKey>,
    len: usize,
    gas_used: u64,
    fees: Amount,
}

impl<'a, S: StateStore> Execution<'a, S> {
    pub fn new(
        genesis: &'a Genesis,
        parent: &'a Header,
        store: &'a S,
        slot: u64,
    ) -> Result<Self, BlockError> {
        if slot <= parent.slot {
            return Err(BlockError::WrongSlot);
        }
        Ok(Self {
            genesis,
            parent,
            state: State::new(store, parent.height),
            slot,
            proposer: Address::from_first_key(genesis.proposer(slot)),
            base_fee: next_base_fee(genesis, parent, slot),
            accounts: BTreeMap::new(),
            keys: BTreeMap::new(),
            len: BLOCK_OVERHEAD,
            gas_used: 0,
            fees: Amount::ZERO,
        })
    }

    pub fn proposer(&self) -> Address {
        self.proposer
    }

    pub fn base_fee(&self) -> Amount {
        self.base_fee
    }

    fn account(&self, address: Address) -> anyhow::Result<Account> {
        match self.accounts.get(&address) {
            Some(account) => Ok(*account),
            None => self.state.account(address),
        }
    }

    /// Runs one transaction. On error, nothing has changed.
    pub fn apply(&mut self, tx: &Transaction) -> Result<(), ApplyError> {
        let body = &tx.body;
        let rules = &self.genesis.rules;

        let tx_len = tx.encode().len();
        let gas = intrinsic_gas(rules, tx_len);
        let len = self.len + tx_len;
        let gas_used = self.gas_used.saturating_add(gas);
        if len > rules.max_block_len as usize || gas_used > rules.gas_limit {
            return Err(ApplyError::BlockFull);
        }

        let mut sender = self.account(body.sender)?;
        let expected = sender.nonce;
        if body.nonce < expected {
            return Err(InvalidTransaction::NonceTooLow { expected }.into());
        }
        if body.nonce > expected {
            return Err(InvalidTransaction::NonceTooHigh { expected }.into());
        }
        if body.gas_limit < gas {
            return Err(InvalidTransaction::GasLimitTooLow { required: gas }.into());
        }
        if body.max_fee_per_gas < self.base_fee {
            return Err(InvalidTransaction::FeeTooLow.into());
        }
        let max_cost = body
            .max_cost()
            .ok_or(TransactionError::CostOverflow)
            .map_err(InvalidTransaction::from)?;
        if sender.balance < max_cost {
            return Err(InvalidTransaction::InsufficientBalance.into());
        }
        if !body.action.is_supported() {
            return Err(InvalidTransaction::ContractsNotSupported.into());
        }

        // The signature comes last, because it is by far the slowest check
        let stored_key = match self.keys.get(&body.sender) {
            Some(key) => Some(key.clone()),
            None => self.state.public_key(body.sender)?,
        };
        tx.verify(self.genesis.chain_id, stored_key.as_ref())
            .map_err(InvalidTransaction::from)?;

        // From here on nothing can fail, except if the state is corrupt
        let tip = body.max_tip_per_gas.min(
            body.max_fee_per_gas
                .checked_sub(self.base_fee)
                .ok_or_else(overflow)?,
        );
        let price = self.base_fee.checked_add(tip).ok_or_else(overflow)?;
        let fee = price.checked_mul(gas).ok_or_else(overflow)?;
        let value = body.action.value();
        let fees = self.fees.checked_add(fee).ok_or_else(overflow)?;

        sender.nonce += 1;
        sender.balance = fee
            .checked_add(value)
            .and_then(|cost| sender.balance.checked_sub(cost))
            .ok_or_else(overflow)?;
        let recipient = match body.action {
            Action::Call { to, .. } => {
                // The recipient may be the sender, whose account just changed
                let mut account = if to == body.sender {
                    sender
                } else {
                    self.account(to)?
                };
                account.balance = account.balance.checked_add(value).ok_or_else(overflow)?;
                Some((to, account))
            }
            Action::Create { .. } | Action::RotateKey { .. } => None,
        };

        self.accounts.insert(body.sender, sender);
        self.accounts.extend(recipient);
        if let Some(key) = &tx.public_key {
            self.keys.insert(body.sender, key.clone());
        }
        if let Action::RotateKey { new_key } = &body.action {
            self.keys.insert(body.sender, new_key.clone());
        }
        self.len = len;
        self.gas_used = gas_used;
        self.fees = fees;
        Ok(())
    }

    /// Pays out the fees and computes the header. `transactions` are the ones
    /// that were applied.
    pub fn finish(
        mut self,
        transactions: &[Transaction],
    ) -> Result<(Header, StateUpdate), BlockError> {
        let percent = u64::from(self.genesis.rules.community_percent);
        let community =
            Amount::from_units(self.fees.checked_mul(percent).ok_or_else(overflow)?.units() / 100);
        let proposer_share = self.fees.checked_sub(community).ok_or_else(overflow)?;
        // One after the other, in case both are the same account
        self.credit(self.genesis.community_pool, community)?;
        self.credit(self.proposer, proposer_share)?;

        let mut changes = BTreeMap::new();
        for (address, account) in &self.accounts {
            changes.insert(StateKey::Account(*address).hash(), encode_account(account));
        }
        for (address, key) in &self.keys {
            let encoded = borsh::to_vec(key).expect("writing to a Vec cannot fail");
            changes.insert(StateKey::PublicKey(*address).hash(), Some(encoded));
        }
        let update = self.state.commit(changes)?;
        let header = Header {
            height: self.parent.height + 1,
            slot: self.slot,
            parent: self.parent.id(),
            state_root: update.root,
            transactions_root: transactions_root(transactions),
            witness_root: witness_root(transactions),
            proposer: self.proposer,
            gas_used: self.gas_used,
            base_fee: self.base_fee,
        };
        Ok((header, update))
    }

    fn credit(&mut self, address: Address, amount: Amount) -> anyhow::Result<()> {
        if amount > Amount::ZERO {
            let mut account = self.account(address)?;
            account.balance = account.balance.checked_add(amount).ok_or_else(overflow)?;
            self.accounts.insert(address, account);
        }
        Ok(())
    }
}
