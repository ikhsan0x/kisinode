use std::collections::{BTreeMap, BTreeSet};

use kisi_core::{
    Action, Address, Amount, MAX_TRANSACTION_LEN, Transaction,
    crypto::{Hash, PublicKey},
    session::Sessions,
    staking::StakeAction,
};

/// Transactions of one sender that may wait at the same time.
const MAX_PER_SENDER: usize = 64;
/// Total size of all waiting transactions: about 50 full blocks.
const MAX_BYTES: usize = 5_000_000;
/// Room within that for check-ins and proofs of cheating. They pay nothing, so they
/// could never push anything out, and the chain depends on them.
const FREE_BYTES: usize = 500_000;
/// Payments of the same sender that a check-in may wait behind, in bytes. They are safe
/// from eviction together with it, so there must not be many.
const BEFORE_FREE_BYTES: usize = 10_000;
/// Check-ins of one validator that may wait. Several devices can have the same wallet.
const MAX_CHECK_INS: usize = 4;
/// Above this, room is scarce: a replacement then has to be worth as much as everything
/// that it drops. Otherwise a cheap one could take back what has pushed out others.
const SCARCE_BYTES: usize = MAX_BYTES / 2;
/// A replacement must pay at least this much more, in percent. Otherwise nodes
/// would have to forward endless replacements that cost next to nothing.
const MIN_FEE_BUMP: u64 = 10;
/// Room within [`MAX_BYTES`] for private transactions (kips/kip-21.md). Nodes send them
/// again and again until they are in a block.
const MAX_PRIVATE_BYTES: usize = 1_000_000;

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
    /// The part of `bytes` that pays nothing.
    free_bytes: usize,
    /// Accepted since the last call of [`Mempool::take_new`].
    new: Vec<Hash>,
    /// Which ones are private, by sender and nonce. Nobody may hear of these, nor of later
    /// ones of the same sender: the gap would tell that there is something in between.
    private: BTreeMap<(Address, u64), Private>,
}

/// A transaction that only validators may see before it is in a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Private {
    pub id: Hash,
    /// Unix time at which everybody drops it.
    pub until: u64,
    /// Whether it was given to this node, which then has to bring it to the validators.
    /// Those who got it from another node keep it to themselves.
    pub own: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PoolError {
    #[error("this transaction is already waiting")]
    AlreadyKnown,
    #[error(
        "a replacement must pay at least {MIN_FEE_BUMP}% more, and as much as all that it drops while many wait"
    )]
    ReplacementTooCheap,
    #[error("the same report or check-in is already waiting")]
    AlreadyReported,
    #[error("too many transactions of this account are waiting")]
    TooManyFromSender,
    #[error("too many transactions are waiting")]
    Full,
    #[error("the transaction is longer than {MAX_TRANSACTION_LEN} bytes")]
    TooLong,
    #[error("too many private transactions are waiting")]
    TooManyPrivate,
    #[error("a transaction that pays nothing cannot be private")]
    FreeIsPublic,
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
    /// How many wait, private ones included.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Also finds private ones, so the answer is not for others.
    pub fn get(&self, id: &Hash) -> Option<&Transaction> {
        let (sender, nonce) = self.ids.get(id)?;
        self.senders.get(sender)?.get(nonce)
    }

    /// How many wait that others may hear of.
    pub fn public_len(&self) -> usize {
        let hidden = self.first_private().into_iter().map(|(sender, nonce)| {
            let waiting = self.senders.get(&sender);
            waiting.map_or(0, |waiting| waiting.range(nonce..).count())
        });
        self.ids.len() - hidden.sum::<usize>()
    }

    /// Like [`Mempool::get`], but only finds what others may hear of.
    pub fn get_public(&self, id: &Hash) -> Option<&Transaction> {
        self.get(id).filter(|_| !self.is_hidden(id))
    }

    /// Nonce of the first private transaction of this sender. What comes before it is
    /// public.
    pub fn first_private_of(&self, sender: Address) -> Option<u64> {
        let mut of_sender = self.private.range((sender, 0)..=(sender, u64::MAX));
        of_sender.next().map(|((_, nonce), _)| *nonce)
    }

    fn first_private(&self) -> BTreeMap<Address, u64> {
        // In falling order, so that the lowest nonce stays
        let private = self.private.keys().rev();
        private.copied().collect()
    }

    fn is_hidden(&self, id: &Hash) -> bool {
        self.ids.get(id).is_some_and(|(sender, nonce)| {
            let first = self.first_private_of(*sender);
            first.is_some_and(|first| first <= *nonce)
        })
    }

    /// What is known about a private transaction that waits.
    pub fn private(&self, id: &Hash) -> Option<Private> {
        self.private.get(self.ids.get(id)?).copied()
    }

    /// Private ones that this node has to bring to the validators, in the order in which
    /// they can accept them.
    pub fn own_private(&self) -> impl Iterator<Item = Private> {
        let private = self.private.values().copied();
        private.filter(|private| private.own)
    }

    /// Drops private transactions whose time is over, and everything after them.
    pub fn expire(&mut self, now: u64) {
        let over = self.private.iter().filter(|(_, p)| p.until <= now);
        let over: Vec<_> = over.map(|(position, _)| *position).collect();
        for (sender, nonce) in over {
            self.remove_from(sender, nonce);
        }
    }

    fn private_bytes(&self) -> usize {
        let waiting = self.private.keys().filter_map(|(sender, nonce)| {
            let tx = self.senders.get(sender)?.get(nonce)?;
            Some(tx.encode().len())
        });
        waiting.sum()
    }

    /// Whether the sender already waits for this to happen.
    pub fn contains(&self, sender: Address, action: &Action) -> bool {
        let waiting = self.senders.get(&sender).into_iter().flatten();
        waiting.into_iter().any(|(_, tx)| tx.body.action == *action)
    }

    /// Whether this validator already waits to check in.
    pub fn checks_in(&self, sender: Address) -> bool {
        self.check_ins(sender) > 0
    }

    fn check_ins(&self, sender: Address) -> usize {
        let is_one = |tx: &&Transaction| match &tx.body.action {
            Action::Stake(action) => action.is_check_in(),
            _ => false,
        };
        self.of(sender).filter(is_one).count()
    }

    /// Whether a proof against this validator already waits, no matter who sends it.
    fn is_reported(&self, validator: Address) -> bool {
        let waiting = self.senders.values().flat_map(BTreeMap::values);
        let mut reports = waiting.filter_map(|tx| reported(&tx.body.action));
        reports.any(|other| other == validator)
    }

    /// Checks what nobody pays for. Nothing could push it out again, so only what the
    /// next blocks need may wait.
    fn check_free(&self, tx: &Transaction, len: usize) -> Result<(), PoolError> {
        if self.free_bytes + len > FREE_BYTES {
            return Err(PoolError::Full);
        }
        let sender = tx.body.sender;
        let most = match reported(&tx.body.action) {
            Some(validator) if self.is_reported(validator) => {
                return Err(PoolError::AlreadyReported);
            }
            // Behind a payment, it could wait forever and keep the same report of others away
            Some(_) => 0,
            None if self.check_ins(sender) >= MAX_CHECK_INS => {
                return Err(PoolError::AlreadyReported);
            }
            None => BEFORE_FREE_BYTES,
        };
        let waiting = self.senders.get(&sender).into_iter().flatten();
        let before = waiting.take_while(|(nonce, _)| **nonce < tx.body.nonce);
        let paying = before.filter(|(_, tx)| !tx.body.action.is_free());
        if paying.map(|(_, tx)| tx.encode().len()).sum::<usize>() > most {
            return Err(PoolError::Full);
        }
        Ok(())
    }

    /// Whether `tx` of `len` bytes is worth as much as what it drops: the transaction
    /// with the same nonce and everything after it. Bytes are what is scarce.
    fn is_worth_it(&self, tx: &Transaction, len: usize) -> bool {
        let waiting = self.senders.get(&tx.body.sender).into_iter().flatten();
        let dropped = waiting.filter(|(nonce, _)| **nonce >= tx.body.nonce);
        let worth = |tx: &Transaction, len: usize| {
            let price = if tx.body.action.is_free() {
                0
            } else {
                tx.body.max_fee_per_gas.units()
            };
            price.saturating_mul(len as u128)
        };
        let lost = dropped.map(|(_, old)| worth(old, old.encode().len()));
        worth(tx, len) >= lost.fold(0, u128::saturating_add)
    }

    /// Senders with a transaction that a session has signed.
    pub fn in_sessions(&self) -> impl Iterator<Item = Address> {
        let waiting = self.senders.iter().filter(|(_, waiting)| {
            let mut signatures = waiting.values().map(|tx| &tx.signature);
            signatures.any(|signature| signature.in_session().is_some())
        });
        waiting.map(|(sender, _)| *sender)
    }

    /// Waiting transactions of this sender, in order.
    pub fn of(&self, sender: Address) -> impl Iterator<Item = &Transaction> {
        let waiting = self.senders.get(&sender).into_iter();
        waiting.flat_map(BTreeMap::values)
    }

    /// Drops what `sender` can no longer do or pay after a new block, and everything after
    /// that. Signatures are not checked again.
    pub fn recheck(&mut self, sender: Address, known: Known, balance: Amount) {
        let (time, mut nonce) = (known.time, known.nonce);
        let mut sessions = known.sessions;
        let mut left = Some(balance);
        let wrong = self.of(sender).find(|tx| {
            let body = &tx.body;
            left = left.and_then(|left| left.checked_sub(body.max_cost()?));
            let mut works = body.nonce == nonce && left.is_some();
            works &= sessions.charge(tx, time).is_ok();
            match &body.action {
                Action::RotateKey { .. } => sessions = Sessions::default(),
                Action::Session(action) => {
                    works &= sessions.apply(body.nonce, time, action).is_ok();
                }
                _ => {}
            }
            nonce += 1;
            !works
        });
        if let Some(nonce) = wrong.map(|tx| tx.body.nonce) {
            self.remove_from(sender, nonce);
        }
    }

    /// Drops what this account can no longer pay for others. `left` is what it has besides
    /// the costs of its own transactions, or `None` if its signatures no longer count.
    pub fn recheck_sponsor(&mut self, sponsor: Address, mut left: Option<Amount>) {
        let mut cuts = Vec::new();
        for (sender, waiting) in &self.senders {
            let mut paid = waiting.values();
            cuts.extend(paid.find_map(|tx| {
                if tx.body.action.sponsor() != Some(sponsor) {
                    return None;
                }
                left = left.and_then(|left| left.checked_sub(tx.body.max_fee()?));
                left.is_none().then_some((*sender, tx.body.nonce))
            }));
        }
        for (sender, nonce) in cuts {
            self.remove_from(sender, nonce);
        }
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

    /// What others may hear of, sorted by sender and nonce, so that they can accept them
    /// one by one.
    pub fn ids_in_order(&self) -> Vec<Hash> {
        let private = self.first_private();
        let is_public = |(sender, nonce): &(Address, u64)| {
            let first = private.get(sender);
            first.is_none_or(|first| nonce < first)
        };
        let ids = self.ids.iter();
        let mut ids: Vec<_> = ids.filter(|(_, at)| is_public(at)).collect();
        ids.sort_by_key(|(_, position)| **position);
        ids.into_iter().map(|(id, _)| *id).collect()
    }

    /// Ids of the transactions that arrived since the last call and still wait. A public
    /// one behind a private one is only told once that one is gone.
    pub fn take_new(&mut self) -> Vec<Hash> {
        let mut new = std::mem::take(&mut self.new);
        new.retain(|id| self.ids.contains_key(id) && self.private(id).is_none());
        let (later, now) = new.into_iter().partition(|id| self.is_hidden(id));
        self.new = later;
        now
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
        self.add(tx, None)
    }

    /// The same for one that others must not hear of.
    pub fn insert_private(&mut self, tx: Transaction, private: Private) -> Result<(), PoolError> {
        self.add(tx, Some(private))
    }

    fn add(&mut self, tx: Transaction, private: Option<Private>) -> Result<(), PoolError> {
        let len = tx.encode().len();
        // The rules of a block allow more, but no node passes on or takes up such a one
        if len > MAX_TRANSACTION_LEN {
            return Err(PoolError::TooLong);
        }
        let waiting = self.senders.get(&tx.body.sender);
        let mut replaces = false;
        if let Some(old) = waiting.and_then(|waiting| waiting.get(&tx.body.nonce)) {
            if old.body == tx.body {
                let position = (tx.body.sender, tx.body.nonce);
                // Whoever has the signed transaction has decided to show it
                if private.is_none() && self.private.remove(&position).is_some() {
                    self.new.push(tx.body.id());
                    return Ok(());
                }
                return Err(PoolError::AlreadyKnown);
            }
            if !pays_enough_more(old, &tx) {
                return Err(PoolError::ReplacementTooCheap);
            }
            if self.bytes > SCARCE_BYTES && !self.is_worth_it(&tx, len) {
                return Err(PoolError::ReplacementTooCheap);
            }
            replaces = true;
        } else if waiting.is_some_and(|waiting| waiting.len() >= MAX_PER_SENDER) {
            return Err(PoolError::TooManyFromSender);
        }
        if private.is_some() {
            if tx.body.action.is_free() {
                return Err(PoolError::FreeIsPublic);
            }
            if self.private_bytes() + len > MAX_PRIVATE_BYTES {
                return Err(PoolError::TooManyPrivate);
            }
        }
        if tx.body.action.is_free() {
            self.check_free(&tx, len)?;
        }
        let evicted = self.make_room(&tx, len)?;
        if replaces {
            // Later ones may rely on the key or the balance that the old one left
            self.remove_from(tx.body.sender, tx.body.nonce);
        }
        for (sender, nonce) in evicted {
            self.remove_from(sender, nonce);
        }
        self.bytes += len;
        if tx.body.action.is_free() {
            self.free_bytes += len;
        }
        let id = tx.body.id();
        self.ids.insert(id, (tx.body.sender, tx.body.nonce));
        match private {
            Some(private) => {
                let position = (tx.body.sender, tx.body.nonce);
                self.private.insert(position, private);
            }
            None => self.new.push(id),
        }
        self.senders
            .entry(tx.body.sender)
            .or_default()
            .insert(tx.body.nonce, tx);
        Ok(())
    }

    /// What has to leave so that `tx` of `len` bytes fits: where to cut the queues of
    /// other senders. Nothing changes if it returns an error.
    ///
    /// A transaction is only worth as much per gas as the cheapest one that has to go
    /// into a block before it. The cheapest queue loses its last one, until there is
    /// room. Each one that leaves has to be worth less than the new one by as much as a
    /// replacement has to pay more.
    fn make_room(&self, tx: &Transaction, len: usize) -> Result<Vec<(Address, u64)>, PoolError> {
        let sender = tx.body.sender;
        let waiting = self.senders.get(&sender).into_iter().flatten();
        let (mut bytes, mut free_bytes) = (self.bytes, self.free_bytes);
        let mut price = tx.body.max_fee_per_gas;
        for (nonce, old) in waiting {
            if *nonce < tx.body.nonce {
                if !old.body.action.is_free() {
                    price = price.min(old.body.max_fee_per_gas);
                }
            } else {
                // The one that it replaces, and what follows
                let len = old.encode().len();
                bytes -= len;
                free_bytes -= if old.body.action.is_free() { len } else { 0 };
            }
        }
        let is_free = tx.body.action.is_free();
        let total = (bytes + len).saturating_sub(MAX_BYTES);
        let paying = (bytes - free_bytes + len).saturating_sub(MAX_BYTES - FREE_BYTES);
        let mut excess = if is_free { total } else { total.max(paying) };
        if excess == 0 {
            return Ok(Vec::new());
        }
        if is_free {
            return Err(PoolError::Full);
        }

        // The worth of every waiting transaction, and the cheapest end of a queue
        let others = self.senders.iter().filter(|(other, _)| **other != sender);
        let mut queues: BTreeMap<Address, Vec<(Amount, &Transaction)>> = others
            .map(|(other, waiting)| {
                let mut worth = Amount::from_units(u128::MAX);
                let queue = waiting.values().map(|tx| {
                    if !tx.body.action.is_free() {
                        worth = worth.min(tx.body.max_fee_per_gas);
                    }
                    (worth, tx)
                });
                (*other, queue.collect())
            })
            .collect();
        let end = |queue: &Vec<(Amount, &Transaction)>| {
            let last = queue.last().filter(|(_, tx)| !tx.body.action.is_free());
            last.map(|(worth, _)| *worth)
        };
        let ends = queues.iter();
        let ends = ends.filter_map(|(other, queue)| Some((end(queue)?, *other)));
        let mut ends: BTreeSet<(Amount, Address)> = ends.collect();
        let mut cuts = BTreeMap::new();
        while excess > 0 {
            let (worth, other) = ends.pop_first().ok_or(PoolError::Full)?;
            if !is_enough_more(worth, price) {
                return Err(PoolError::Full);
            }
            let queue = queues.get_mut(&other).ok_or(PoolError::Full)?;
            let (_, last) = queue.pop().ok_or(PoolError::Full)?;
            excess = excess.saturating_sub(last.encode().len());
            cuts.insert(other, last.body.nonce);
            ends.extend(end(queue).map(|worth| (worth, other)));
        }
        Ok(cuts.into_iter().collect())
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
            let len = tx.encode().len();
            self.bytes -= len;
            if tx.body.action.is_free() {
                self.free_bytes -= len;
            }
            self.ids.remove(&tx.body.id());
            self.private.remove(&(sender, tx.body.nonce));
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

/// Who is accused by a report.
fn reported(action: &Action) -> Option<Address> {
    match action {
        Action::Stake(StakeAction::Report(proof)) => Some(proof.validator),
        _ => None,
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

/// Whether `new` is at least [`MIN_FEE_BUMP`] percent more than `old`.
fn is_enough_more(old: Amount, new: Amount) -> bool {
    let required = old.checked_mul(100 + MIN_FEE_BUMP);
    required.is_some_and(|required| new.checked_mul(100) >= Some(required))
}

fn pays_enough_more(old: &Transaction, new: &Transaction) -> bool {
    let enough = is_enough_more;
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
        consensus::VoteKind,
        staking::DoubleVote,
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
    fn a_transaction_that_is_too_long_is_not_taken() {
        let mut long = tx(0, 0, 100, 1);
        long.body.action = Action::Call {
            to: long.body.sender,
            value: Amount::ZERO,
            input: vec![0; MAX_TRANSACTION_LEN],
        };
        let mut pool = Mempool::default();
        assert_eq!(pool.insert(long), Err(PoolError::TooLong));
        assert_eq!((pool.len(), pool.bytes), (0, 0));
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

    /// A transaction of about 54 KB, of which about 93 fill the pool.
    fn large(sender: u32, nonce: u64, max_fee: u128) -> Transaction {
        let mut tx = tx(sender, nonce, max_fee, 1);
        if let Action::Call { input, .. } = &mut tx.body.action {
            *input = vec![1; 50_000];
        }
        tx
    }

    /// Full of large transactions of two senders: 47 of the second one, which pay
    /// 200, and as many of the first one as there is room for, which pay 100.
    fn full() -> (Mempool, [u64; 2]) {
        let mut pool = pool((0..47).map(|nonce| large(1, nonce, 200)));
        let mut cheap = 0;
        while pool.insert(large(0, cheap, 100)).is_ok() {
            cheap += 1;
        }
        (pool, [cheap, 47])
    }

    /// Small ones of a third sender, into the gap that is left.
    fn top_up(pool: &mut Mempool, max_fee: u128) {
        for nonce in 0..MAX_PER_SENDER as u64 {
            let tx = tx(5, nonce, max_fee, 1);
            if pool.bytes - pool.free_bytes + tx.encode().len() > MAX_BYTES - FREE_BYTES {
                return;
            }
            pool.insert(tx).unwrap();
        }
    }

    fn nonces(pool: &Mempool, sender: u32) -> Vec<u64> {
        let sender = tx(sender, 0, 1, 1).body.sender;
        let waiting = pool.senders.get(&sender).into_iter().flatten();
        waiting.map(|(nonce, _)| *nonce).collect()
    }

    #[test]
    fn a_full_pool_trades_the_cheapest_end_for_a_better_payer() {
        let (mut pool, [cheap, dear]) = full();
        assert_eq!(pool.insert(large(2, 0, 109)), Err(PoolError::Full));
        assert_eq!(pool.insert(large(2, 0, 110)), Ok(()));
        // The last one left, so there is no gap
        assert_eq!(nonces(&pool, 0), (0..cheap - 1).collect::<Vec<_>>());
        assert_eq!(nonces(&pool, 1).len() as u64, dear);
        assert_eq!(pool.bytes, total_bytes(&pool));
    }

    #[test]
    fn a_replacement_counts_what_it_replaces_only_once() {
        let (mut pool, [cheap, _]) = full();
        // The cheapest of all, which gets replaced by a larger one
        pool.remove_from(tx(0, 0, 1, 1).body.sender, cheap - 1);
        assert_eq!(pool.insert(large(3, 0, 50)), Ok(()));
        top_up(&mut pool, 200);
        let mut larger = large(3, 0, 200);
        larger.body.max_tip_per_gas = Amount::from_units(2);
        if let Action::Call { input, .. } = &mut larger.body.action {
            *input = vec![1; 60_000];
        }
        assert_eq!(pool.insert(larger), Ok(()));
        assert_eq!(nonces(&pool, 0).len() as u64, cheap - 2);
        assert!(pool.bytes <= MAX_BYTES - FREE_BYTES);
        assert_eq!(pool.bytes, total_bytes(&pool));
    }

    #[test]
    fn nothing_leaves_unless_everything_that_has_to_pays_less() {
        let mut pool = pool([tx(0, 0, 100, 1)]);
        for sender in [1, 2] {
            let mut nonce = 0;
            while nonce < 47 && pool.insert(large(sender, nonce, 200)).is_ok() {
                nonce += 1;
            }
        }
        top_up(&mut pool, 200);
        // One small one is cheap, and all others pay more than the new one
        let before = pool.ids_in_order();
        assert_eq!(pool.insert(large(3, 0, 150)), Err(PoolError::Full));
        assert_eq!(pool.ids_in_order(), before);
    }

    #[test]
    fn a_dear_one_behind_a_cheap_one_is_worth_no_more() {
        let (mut pool, [cheap, _]) = full();
        // It fits in place of the last one, and cannot go into a block before the others
        pool.remove_from(tx(0, 0, 1, 1).body.sender, cheap - 1);
        assert_eq!(pool.insert(large(0, cheap - 1, 10_000)), Ok(()));
        assert_eq!(pool.insert(large(2, 0, 110)), Ok(()));
        assert_eq!(nonces(&pool, 0).len() as u64, cheap - 1);
    }

    #[test]
    fn a_replacement_without_room_changes_nothing() {
        let (mut pool, [cheap, _]) = full();
        top_up(&mut pool, 200);
        let before = pool.ids_in_order();
        // The last cheap one cannot make way for a larger one without pushing out others
        let mut larger = large(0, cheap - 1, 111);
        larger.body.max_tip_per_gas = Amount::from_units(2);
        if let Action::Call { input, .. } = &mut larger.body.action {
            *input = vec![1; 60_000];
        }
        assert_eq!(pool.insert(larger), Err(PoolError::Full));
        assert_eq!(pool.ids_in_order(), before);
    }

    #[test]
    fn a_free_transaction_at_the_end_keeps_its_queue() {
        let mut check_in = tx(3, 1, 0, 0);
        check_in.body.action = Action::Stake(kisi_core::staking::StakeAction::CheckIn);
        let (mut pool, _) = full();
        pool.remove_from(tx(0, 0, 1, 1).body.sender, 0);
        // The cheapest payment there is, right before a check-in
        assert_eq!(pool.insert(tx(3, 0, 10, 1)), Ok(()));
        assert_eq!(pool.insert(check_in), Ok(()));
        for nonce in 0..MAX_PER_SENDER as u64 {
            let _ = pool.insert(large(4, nonce, 1_000_000));
        }
        assert_eq!(nonces(&pool, 3), [0, 1]);
    }

    fn check_in(sender: u32, nonce: u64) -> Transaction {
        let mut tx = tx(sender, nonce, 0, 0);
        tx.body.action = Action::Stake(StakeAction::CheckIn);
        tx
    }

    /// A proof against the validator with this number. Nothing here checks it.
    fn report(sender: u32, nonce: u64, validator: u8) -> Transaction {
        let signature = tx(sender, nonce, 0, 0).signature;
        let vote = |block: u8| ([block; 32], signature.clone());
        let proof = DoubleVote {
            validator: Address::from_bytes([validator; 20]),
            kind: VoteKind::Prevote,
            height: 1,
            slot: 1,
            votes: [vote(1), vote(2)],
        };
        let mut tx = tx(sender, nonce, 0, 0);
        tx.body.action = Action::Stake(StakeAction::Report(Box::new(proof)));
        tx
    }

    #[test]
    fn free_transactions_cannot_take_the_room_of_payments() {
        let mut pool = pool([report(0, 0, 1)]);
        // One proof is enough, whoever sends it
        let known = Err(PoolError::AlreadyReported);
        assert_eq!(pool.insert(report(0, 1, 1)), known);
        assert_eq!(pool.insert(report(1, 0, 1)), known);
        assert_eq!(pool.insert(report(1, 0, 2)), Ok(()));
        for nonce in 0..MAX_CHECK_INS as u64 {
            assert_eq!(pool.insert(check_in(2, nonce)), Ok(()));
        }
        assert_eq!(pool.insert(check_in(2, MAX_CHECK_INS as u64)), known);
        let mut sender = 3;
        while pool.insert(check_in(sender, 0)).is_ok() {
            sender += 1;
        }
        assert!(pool.bytes <= FREE_BYTES, "{}", pool.bytes);
        assert_eq!(pool.insert(tx(sender, 0, 100, 1)), Ok(()));
    }

    #[test]
    fn a_free_transaction_protects_only_a_few_bytes_before_it() {
        let mut pool = pool([large(0, 0, 100)]);
        assert_eq!(pool.insert(check_in(0, 1)), Err(PoolError::Full));
        pool.remove_from(tx(0, 0, 1, 1).body.sender, 0);
        assert_eq!(pool.insert(tx(0, 0, 100, 1)), Ok(()));
        // It could keep everybody else from reporting the same
        assert_eq!(pool.insert(report(0, 1, 1)), Err(PoolError::Full));
        assert_eq!(pool.insert(check_in(0, 1)), Ok(()));
        assert_eq!(pool.insert(report(0, 2, 1)), Err(PoolError::Full));
    }

    #[test]
    fn what_has_pushed_out_others_cannot_be_taken_back_cheaply() {
        let (mut pool, [cheap, dear]) = full();
        for nonce in 0..cheap {
            assert_eq!(pool.insert(large(2, nonce, 110)), Ok(()));
        }
        assert_eq!(nonces(&pool, 0).len(), 0);
        let refused = Err(PoolError::ReplacementTooCheap);
        let small = |max_fee| tx(2, 0, max_fee, 2);
        assert_eq!(pool.insert(small(200)), refused);
        assert_eq!(pool.insert(large(2, 0, 121)), refused);
        // Enough for all that leave with it
        let enough = 110 * u128::from(cheap) * 54_000 / 2_000;
        assert_eq!(pool.insert(small(enough)), Ok(()));
        assert_eq!(nonces(&pool, 2), [0]);
        assert_eq!(pool.bytes, total_bytes(&pool));
        // There is enough room for everybody now
        pool.remove_from(tx(1, 0, 1, 1).body.sender, 5);
        assert!(dear > 5);
        let next = tx(1, 0, 220, 2);
        assert_eq!(pool.insert(next), Ok(()));
        assert_eq!(nonces(&pool, 1), [0]);
    }

    #[test]
    fn free_transactions_have_room_that_others_cannot_take() {
        let (mut pool, _) = full();
        top_up(&mut pool, 100);
        let mut check_in = tx(3, 0, 0, 0);
        check_in.body.action = Action::Stake(kisi_core::staking::StakeAction::CheckIn);
        assert_eq!(pool.insert(check_in), Ok(()));
        assert!(pool.bytes > MAX_BYTES - FREE_BYTES);
        // It stays, however much somebody pays
        for nonce in 0..20 {
            let _ = pool.insert(large(4, nonce, 1_000_000));
        }
        assert_eq!(nonces(&pool, 3), [0]);
        assert_eq!(pool.bytes, total_bytes(&pool));
        assert!(pool.bytes - pool.free_bytes <= MAX_BYTES - FREE_BYTES);
        pool.remove_from(tx(3, 0, 1, 1).body.sender, 0);
        assert_eq!(pool.free_bytes, 0);
    }

    fn hide(pool: &mut Mempool, tx: Transaction, until: u64) -> Result<(), PoolError> {
        let (id, own) = (tx.body.id(), true);
        pool.insert_private(tx, Private { id, until, own })
    }

    #[test]
    fn nobody_hears_of_what_waits_behind_a_private_transaction() {
        let (first, second, third) = (tx(0, 0, 100, 1), tx(0, 1, 100, 1), tx(0, 2, 100, 1));
        let other = tx(1, 0, 100, 1);
        let sender = first.body.sender;
        let id = |tx: &Transaction| tx.body.id();
        let mut pool = pool([first.clone()]);
        hide(&mut pool, second.clone(), 10).unwrap();
        pool.insert(third.clone()).unwrap();
        pool.insert(other.clone()).unwrap();
        let mut public = vec![id(&first), id(&other)];
        assert_eq!(pool.take_new(), public);
        public.sort_by_key(|id| pool.get(id).unwrap().body.sender);
        assert_eq!(pool.ids_in_order(), public);
        assert_eq!((pool.len(), pool.public_len()), (4, 2));
        assert_eq!(pool.first_private_of(sender), Some(1));
        for hidden in [&second, &third] {
            assert!(pool.get_public(&id(hidden)).is_none() && pool.get(&id(hidden)).is_some());
        }
        // A validator builds its block from all of them
        assert_eq!(pool.best(Amount::from_units(10)).len(), 4);
        assert!(pool.take_new().is_empty());
        // Others need the third one as soon as the second one is in a block
        pool.advance(sender, 2);
        assert_eq!(pool.take_new(), [id(&third)]);
        assert_eq!((pool.len(), pool.public_len()), (2, 2));
        assert!(pool.private.is_empty());
    }

    #[test]
    fn private_transactions_end_and_have_limited_room() {
        let mut pool = pool([]);
        hide(&mut pool, tx(0, 0, 100, 1), 10).unwrap();
        pool.insert(tx(0, 1, 100, 1)).unwrap();
        hide(&mut pool, tx(1, 0, 100, 1), 20).unwrap();
        pool.expire(9);
        assert_eq!(pool.len(), 3);
        pool.expire(10);
        assert_eq!((pool.len(), pool.private.len()), (1, 1));
        // Replaced by a public one, which everybody may know
        pool.insert(tx(1, 0, 110, 2)).unwrap();
        assert_eq!((pool.public_len(), pool.private.len()), (1, 0));
        assert_eq!(pool.own_private().count(), 0);

        let mut nonce = 0;
        while hide(&mut pool, large(2, nonce, 1_000), 10).is_ok() {
            nonce += 1;
        }
        let refused = hide(&mut pool, large(3, 0, 1_000), 10);
        assert_eq!(refused, Err(PoolError::TooManyPrivate));
        assert!(pool.private_bytes() <= MAX_PRIVATE_BYTES);
        assert_eq!(pool.insert(large(3, 0, 1_000)), Ok(()));
        // The whole room is there again
        pool.expire(10);
        assert_eq!(hide(&mut pool, large(2, 0, 1_000), 20), Ok(()));

        let free = hide(&mut pool, check_in(4, 0), 20);
        assert_eq!(free, Err(PoolError::FreeIsPublic));
    }
}
