use std::collections::BTreeMap;

use kisi_core::{
    Action, Address, Amount, Transaction,
    crypto::{Hash, PublicKey},
    session::Sessions,
};

/// Transactions of one sender that may wait at the same time.
const MAX_PER_SENDER: usize = 64;
/// Total size of all waiting transactions: about 50 full blocks.
const MAX_BYTES: usize = 5_000_000;
/// A replacement must pay at least this much more, in percent. Otherwise nodes
/// would have to forward endless replacements that cost next to nothing.
const MIN_FEE_BUMP: u64 = 10;

/// Valid transactions that wait for a block.
///
/// Each sender's transactions form a gapless sequence of nonces that starts at
/// the nonce in the ledger.
#[derive(Default)]
pub struct Mempool {
    senders: BTreeMap<Address, BTreeMap<u64, Transaction>>,
    /// Finds a transaction by its id.
    ids: BTreeMap<Hash, (Address, u64)>,
    bytes: usize,
    /// Accepted since the last call of [`Mempool::take_new`].
    new: Vec<Hash>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PoolError {
    #[error("this transaction is already waiting")]
    AlreadyKnown,
    #[error("a replacement must pay at least {MIN_FEE_BUMP}% more")]
    ReplacementTooCheap,
    #[error("too many transactions of this account are waiting")]
    TooManyFromSender,
    #[error("too many transactions are waiting")]
    Full,
}

/// What the pool knows about a sender on top of the ledger.
pub struct Pending {
    /// Nonce of the next new transaction.
    pub next_nonce: u64,
    /// Key that a transaction must be signed with, or `None` if it must bring its
    /// own.
    pub key: Option<PublicKey>,
    /// Most that the waiting transactions can cost together.
    pub reserved: Amount,
    /// With what is left of their limits.
    pub sessions: Sessions,
}

/// What the ledger says about a sender.
pub struct Known {
    pub nonce: u64,
    pub key: Option<PublicKey>,
    pub sessions: Sessions,
    /// Unix time of the next block.
    pub time: u64,
}

impl Mempool {
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn get(&self, id: &Hash) -> Option<&Transaction> {
        let (sender, nonce) = self.ids.get(id)?;
        self.senders.get(sender)?.get(nonce)
    }

    /// Whether the sender already waits for this to happen.
    pub fn contains(&self, sender: Address, action: &Action) -> bool {
        let waiting = self.senders.get(&sender).into_iter().flatten();
        waiting.into_iter().any(|(_, tx)| tx.body.action == *action)
    }

    /// Whether this validator already waits to check in.
    pub fn checks_in(&self, sender: Address) -> bool {
        let waiting = self.senders.get(&sender).into_iter().flatten();
        waiting.into_iter().any(|(_, tx)| match &tx.body.action {
            Action::Stake(action) => action.is_check_in(),
            _ => false,
        })
    }

    /// Most that this account may have to pay for others, not counting a transaction
    /// that would be replaced.
    pub fn promised(&self, sponsor: Address, except: (Address, u64)) -> Amount {
        let others = self.senders.iter().flat_map(|(sender, waiting)| {
            let waiting = waiting.iter();
            waiting.filter(move |(nonce, _)| (*sender, **nonce) != except)
        });
        let paid = others.filter(|(_, tx)| tx.body.action.sponsor() == Some(sponsor));
        let fees = paid.filter_map(|(_, tx)| tx.body.max_fee());
        Amount::from_units(fees.map(Amount::units).fold(0, u128::saturating_add))
    }

    /// Sorted by sender and nonce, so that others can accept them one by one.
    pub fn ids_in_order(&self) -> Vec<Hash> {
        let mut ids: Vec<_> = self.ids.iter().collect();
        ids.sort_by_key(|(_, position)| **position);
        ids.into_iter().map(|(id, _)| *id).collect()
    }

    /// Ids of the transactions that arrived since the last call and still wait.
    pub fn take_new(&mut self) -> Vec<Hash> {
        let mut new = std::mem::take(&mut self.new);
        new.retain(|id| self.ids.contains_key(id));
        new
    }

    /// State of `sender` right before its transaction `nonce`, given the values
    /// from the ledger. Counts only waiting transactions with lower nonces.
    pub fn pending(&self, sender: Address, nonce: Option<u64>, known: Known) -> Pending {
        let time = known.time;
        let mut pending = Pending {
            next_nonce: known.nonce,
            key: known.key,
            reserved: Amount::ZERO,
            sessions: known.sessions,
        };
        let Some(waiting) = self.senders.get(&sender) else {
            return pending;
        };
        for tx in waiting.range(..nonce.unwrap_or(u64::MAX)).map(|(_, tx)| tx) {
            pending.next_nonce = tx.body.nonce + 1;
            if let Some(key) = &tx.public_key {
                pending.key = Some(key.clone());
            }
            match &tx.body.action {
                Action::RotateKey { new_key } => {
                    pending.key = Some(new_key.clone());
                    pending.sessions = Sessions::default();
                }
                // Both worked when the transaction was accepted. If its session has
                // ended since, the block will not take it
                Action::Session(action) => {
                    let _ = pending.sessions.apply(tx.body.nonce, time, action);
                }
                _ => {
                    let _ = pending.sessions.charge(tx, time);
                }
            }
            pending.reserved = tx
                .body
                .max_cost()
                .and_then(|cost| pending.reserved.checked_add(cost))
                .expect("checked when the transaction was accepted");
        }
        pending
    }

    /// Adds a transaction whose signature, nonce and balance were checked.
    pub fn insert(&mut self, tx: Transaction) -> Result<(), PoolError> {
        let len = tx.encode().len();
        let waiting = self.senders.get(&tx.body.sender);
        if let Some(old) = waiting.and_then(|waiting| waiting.get(&tx.body.nonce)) {
            if old.body == tx.body {
                return Err(PoolError::AlreadyKnown);
            }
            if !pays_enough_more(old, &tx) {
                return Err(PoolError::ReplacementTooCheap);
            }
            // Later ones may rely on the key or the balance that the old one left
            self.remove_from(tx.body.sender, tx.body.nonce);
        } else if waiting.is_some_and(|waiting| waiting.len() >= MAX_PER_SENDER) {
            return Err(PoolError::TooManyFromSender);
        }
        if self.bytes + len > MAX_BYTES {
            return Err(PoolError::Full);
        }
        self.bytes += len;
        let id = tx.body.id();
        self.ids.insert(id, (tx.body.sender, tx.body.nonce));
        self.new.push(id);
        self.senders
            .entry(tx.body.sender)
            .or_default()
            .insert(tx.body.nonce, tx);
        Ok(())
    }

    /// Drops the transaction with `nonce` and everything after it.
    fn remove_from(&mut self, sender: Address, nonce: u64) {
        if let Some(waiting) = self.senders.get_mut(&sender) {
            let removed = waiting.split_off(&nonce);
            self.forget(sender, removed);
        }
    }

    /// Updates the totals after `removed` was taken out of `senders`.
    fn forget(&mut self, sender: Address, removed: BTreeMap<u64, Transaction>) {
        for tx in removed.values() {
            self.bytes -= tx.encode().len();
            self.ids.remove(&tx.body.id());
        }
        if self.senders.get(&sender).is_some_and(BTreeMap::is_empty) {
            self.senders.remove(&sender);
        }
    }

    /// Drops an invalid transaction. Later ones of the sender go too, since they
    /// can never follow it.
    pub fn remove(&mut self, id: &Hash) {
        if let Some((sender, nonce)) = self.ids.get(id).copied() {
            self.remove_from(sender, nonce);
        }
    }

    /// Forgets the transactions of `sender` that a new block made obsolete.
    pub fn advance(&mut self, sender: Address, ledger_nonce: u64) {
        if let Some(waiting) = self.senders.get_mut(&sender) {
            let kept = waiting.split_off(&ledger_nonce);
            let done = std::mem::replace(waiting, kept);
            self.forget(sender, done);
        }
    }

    /// Transactions for the next block, best paying first, but never before an
    /// earlier one of the same sender. Leaves out those that cannot pay
    /// `base_fee`, which may fall again.
    pub fn best(&self, base_fee: Amount) -> Vec<Transaction> {
        let mut queues: Vec<_> = self
            .senders
            .values()
            .map(|waiting| waiting.values().peekable())
            .collect();
        let mut best = Vec::new();
        loop {
            let next = queues
                .iter_mut()
                .filter_map(|queue| {
                    let tip = tip(queue.peek()?, base_fee)?;
                    Some((tip, queue))
                })
                .max_by_key(|(tip, _)| *tip);
            match next {
                Some((_, queue)) => best.extend(queue.next().cloned()),
                None => return best,
            }
        }
    }
}

/// What the proposer earns per gas, or `None` below the base fee.
fn tip(tx: &Transaction, base_fee: Amount) -> Option<Amount> {
    // Pays nothing, but everybody depends on it, so it comes first
    if tx.body.action.is_free() {
        return Some(Amount::from_units(u128::MAX));
    }
    let above_base = tx.body.max_fee_per_gas.checked_sub(base_fee)?;
    Some(above_base.min(tx.body.max_tip_per_gas))
}

fn pays_enough_more(old: &Transaction, new: &Transaction) -> bool {
    let enough = |old: Amount, new: Amount| {
        let required = old.checked_mul(100 + MIN_FEE_BUMP);
        required.is_some_and(|required| new.checked_mul(100) >= Some(required))
    };
    // Zero is at least 10% more than zero, but a free one must not go around forever. Its
    // price only names a device
    !new.body.action.is_free()
        && new.body.max_fee_per_gas > old.body.max_fee_per_gas
        && enough(old.body.max_fee_per_gas, new.body.max_fee_per_gas)
        && enough(old.body.max_tip_per_gas, new.body.max_tip_per_gas)
}

#[cfg(test)]
mod tests {
    use kisi_core::{
        TransactionBody,
        wallet::{Account, SeedPhrase},
    };

    use super::*;

    fn tx(sender: u32, nonce: u64, max_fee: u128, tip: u128) -> Transaction {
        let account = Account::new(&SeedPhrase::from_entropy(&[0; 32]), sender, 0);
        let body = TransactionBody {
            chain_id: 1,
            nonce,
            sender: account.address(),
            gas_limit: 1_000,
            max_fee_per_gas: Amount::from_units(max_fee),
            max_tip_per_gas: Amount::from_units(tip),
            action: Action::Call {
                to: account.address(),
                value: Amount::ZERO,
                input: Vec::new(),
            },
        };
        account.sign(body, nonce == 0, &[0; 32])
    }

    fn pool(txs: impl IntoIterator<Item = Transaction>) -> Mempool {
        let mut pool = Mempool::default();
        txs.into_iter().for_each(|tx| pool.insert(tx).unwrap());
        pool
    }

    fn total_bytes(pool: &Mempool) -> usize {
        let ids = pool.ids_in_order();
        let found = ids.iter().map(|id| pool.get(id).unwrap());
        found.map(|tx| tx.encode().len()).sum()
    }

    #[test]
    fn best_paying_first_but_nonces_in_order() {
        let (cheap, rich) = (tx(0, 0, 100, 1), tx(0, 1, 100, 50));
        let middle = tx(1, 0, 100, 10);
        let too_low = tx(2, 0, 9, 9);
        let pool = pool([cheap.clone(), rich.clone(), middle.clone(), too_low]);
        let base_fee = Amount::from_units(10);
        assert_eq!(pool.best(base_fee), [middle, cheap, rich]);
    }

    #[test]
    fn a_replacement_must_pay_more_and_drops_what_follows() {
        let mut pool = pool([tx(0, 0, 100, 10), tx(0, 1, 100, 10), tx(0, 2, 100, 10)]);
        let refused = Err(PoolError::ReplacementTooCheap);
        assert_eq!(pool.insert(tx(0, 1, 100, 10)), Err(PoolError::AlreadyKnown));
        assert_eq!(pool.insert(tx(0, 1, 109, 11)), refused);
        assert_eq!(pool.insert(tx(0, 1, 110, 10)), refused);
        assert_eq!(pool.len(), 3);
        assert_eq!(pool.insert(tx(0, 1, 110, 11)), Ok(()));
        assert_eq!(pool.len(), 2);
        assert_eq!(pool.bytes, total_bytes(&pool));
    }

    #[test]
    fn included_and_invalid_transactions_leave() {
        let mut pool = pool((0..4).map(|nonce| tx(0, nonce, 100, 10)));
        let sender = tx(0, 0, 1, 1).body.sender;
        pool.advance(sender, 1);
        assert_eq!(pool.len(), 3);
        pool.remove(&tx(0, 2, 100, 10).body.id());
        assert_eq!(pool.len(), 1);
        assert_eq!(pool.bytes, total_bytes(&pool));
        assert_eq!(pool.take_new(), [tx(0, 1, 100, 10).body.id()]);
        assert_eq!(pool.take_new(), [[0u8; 32]; 0]);
        pool.advance(sender, 9);
        assert_eq!((pool.len(), pool.bytes), (0, 0));
    }

    #[test]
    fn one_sender_cannot_fill_the_pool() {
        let limit = MAX_PER_SENDER as u64;
        let mut pool = pool((0..limit).map(|nonce| tx(0, nonce, 100, 10)));
        assert_eq!(
            pool.insert(tx(0, limit, 100, 10)),
            Err(PoolError::TooManyFromSender)
        );
        assert_eq!(pool.insert(tx(1, 0, 100, 10)), Ok(()));
    }
}
