use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use kisi_consensus::Memory;
use kisi_core::{
    Action, Address, Amount, ChainSpec, Extended, Genesis, MAX_TRANSACTION_LEN, Transaction,
    block::{Block, Header},
    consensus::Certificate,
    crypto::{Domain, Hash, PublicKey},
    evm::{CallError, MAX_CALL_GAS, MAX_INIT_CODE_LEN, Outcome},
    ledger::{
        ApplyError, Automatic, BlockError, BlockResult, InvalidTransaction, Ledger, Simulation,
        check_stake, genesis_block, has_due_calls, intrinsic_gas, next_base_fee, required_gas,
        validators_after, verify_block,
    },
    staking::DoubleVote,
    state::Account,
};
use kisi_net::Message;

use crate::{
    Fault, Storage,
    claim::{self, Claim},
    mempool::{Known, Mempool, Pending, PoolError, Private},
    round::{Round, Signer},
    snapshot::Trust,
};

/// For so many blocks, a signature with the old key of an account is nobody's fault.
const NEW_KEY_BLOCKS: u64 = 100;
/// How long a private transaction can wait for a block before everybody drops it. Nobody
/// else knows it, so nobody else could bring it back.
pub const MAX_PRIVATE_SECONDS: u64 = 300;

/// The chain of one node together with the transactions waiting for a block.
pub struct Node<S> {
    pub(crate) spec: ChainSpec,
    pub(crate) store: S,
    pub(crate) tip: Header,
    pub(crate) mempool: Mempool,
    /// Accounts with a new key, and the height since which they have it. Others may not
    /// have that block yet.
    pub(crate) new_keys: BTreeMap<Address, u64>,
    /// The vote on the block after the tip.
    pub(crate) round: Round,
    /// Set if this node is a validator.
    pub(crate) signer: Option<Signer>,
    /// Set if it ever was one that votes carefully.
    pub(crate) claim: Option<Claim>,
    /// Own votes and proposals that the network has to send.
    pub(crate) outbox: Vec<Message>,
    pub(crate) faults: Vec<Fault>,
    /// Contradicting votes that this validator will report.
    pub(crate) proofs: Vec<DoubleVote>,
    pub(crate) outdated: bool,
    pub(crate) trust: Trust,
}

#[derive(Debug, thiserror::Error)]
pub enum SubmitError {
    #[error(transparent)]
    Invalid(#[from] InvalidTransaction),
    #[error("the transaction does not fit into any block")]
    TooLargeForBlock,
    #[error(transparent)]
    Pool(#[from] PoolError),
    #[error(transparent)]
    Storage(#[from] anyhow::Error),
}

impl From<ApplyError> for SubmitError {
    fn from(error: ApplyError) -> Self {
        match error {
            ApplyError::Invalid(error) => Self::Invalid(error),
            ApplyError::BlockFull => Self::TooLargeForBlock,
            ApplyError::Storage(error) => Self::Storage(error),
        }
    }
}

impl<S: Storage> Node<S> {
    /// Continues the chain in `store`, or starts it with block 0.
    pub fn with_store(spec: ChainSpec, mut store: S) -> Result<Self> {
        let tip = match store.tip()? {
            Some(tip) => {
                let first = store.header(0)?.context("block 0 is missing")?;
                ensure!(
                    first.parent == spec.hash(),
                    "the stored chain belongs to another genesis"
                );
                ensure!(
                    Ledger::at(&tip, &store).state_root()? == tip.state_root,
                    "the stored state does not match the newest block"
                );
                tip
            }
            None => {
                let (header, update) = genesis_block(&spec, &store)?;
                store.append_genesis(&header, update)?;
                header
            }
        };
        let validators = validators_after(&spec, &tip, &store)?;
        let claim = claim::read(store.claim()?);
        let mut node = Self {
            round: Round::new(validators, None, tip.slot, Memory::default()),
            spec,
            store,
            tip,
            mempool: Mempool::default(),
            new_keys: BTreeMap::new(),
            signer: None,
            claim,
            outbox: Vec::new(),
            faults: Vec::new(),
            proofs: Vec::new(),
            outdated: false,
            trust: Trust::default(),
        };
        node.find_snapshot()?;
        Ok(node)
    }

    /// The chain as it is now, for reading `store`, which has to show it just like
    /// that. The copy has no waiting transactions and does not vote, so only what
    /// asks neither may use it. It stays as it is while this node goes on.
    pub fn reader<R: Storage>(&self, store: R) -> Result<Node<R>> {
        let validators = validators_after(&self.spec, &self.tip, &store)?;
        Ok(Node {
            round: Round::new(validators, None, self.round.slot(), Memory::default()),
            spec: self.spec.clone(),
            store,
            tip: self.tip.clone(),
            mempool: Mempool::default(),
            new_keys: BTreeMap::new(),
            signer: None,
            claim: None,
            outbox: Vec::new(),
            faults: Vec::new(),
            proofs: Vec::new(),
            outdated: self.outdated,
            trust: Trust::default(),
        })
    }

    pub fn spec(&self) -> &ChainSpec {
        &self.spec
    }

    pub fn genesis(&self) -> &Genesis {
        self.spec.genesis()
    }

    /// Whether the validators follow rules that this program does not know. It
    /// can then no longer keep up, and has to be updated.
    pub fn is_outdated(&self) -> bool {
        self.outdated
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// For what a storage offers beyond [`Storage`]. Writing blocks or state
    /// through it would leave the node with a wrong tip.
    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    pub fn tip(&self) -> &Header {
        &self.tip
    }

    /// How many transactions wait, apart from private ones.
    pub fn waiting(&self) -> usize {
        self.mempool.public_len()
    }

    pub(crate) fn mempool(&mut self) -> &mut Mempool {
        &mut self.mempool
    }

    /// Earlier transactions of a sender come before later ones.
    pub fn waiting_ids(&self) -> Vec<Hash> {
        self.mempool.ids_in_order()
    }

    /// A transaction that waits for a block. Does not find private ones, nor those that
    /// wait behind one.
    pub fn waiting_transaction(&self, id: &Hash) -> Option<&Transaction> {
        self.mempool.get_public(id)
    }

    /// Until when a private transaction waits for a block, if it still does.
    pub fn private_until(&self, id: &Hash) -> Option<u64> {
        self.mempool.private(id).map(|private| private.until)
    }

    /// Lowest base fee that the next block can have.
    pub fn base_fee(&self) -> Amount {
        next_base_fee(&self.spec, &self.tip, self.tip.slot + 1)
    }

    pub fn account(&self, address: Address) -> Result<Account> {
        self.ledger().account(address)
    }

    /// The state after the newest block.
    pub fn ledger(&self) -> Ledger<'_, S> {
        Ledger::at(&self.tip, &self.store)
    }

    /// The earliest slot that the next block can have. Without transactions there
    /// are no blocks, so the tip alone may be from long ago.
    pub fn next_slot(&self) -> u64 {
        self.round.slot().max(self.tip.slot + 1)
    }

    /// Whether the next block can create and call contracts.
    pub fn has_contracts(&self) -> bool {
        self.spec.contracts_at(self.next_slot())
    }

    /// Whether the next block can contain stakes.
    pub fn has_stakes(&self) -> bool {
        self.spec.staking_at(self.next_slot()).is_some()
    }

    /// Whether the next block can have batches, sessions and random numbers.
    pub fn is_extended(&self) -> bool {
        self.spec.extended_at(self.next_slot())
    }

    /// Tries out a call as if it was in the next block.
    pub fn simulate(&self, call: &Simulation) -> Result<Outcome, CallError> {
        call.run(&self.spec, &self.tip, &self.store, self.next_slot())
    }

    /// See [`Simulation::estimate_gas`].
    pub fn estimate_gas(&self, call: &Simulation) -> Result<Result<u64, Outcome>, CallError> {
        call.estimate_gas(&self.spec, &self.tip, &self.store, self.next_slot())
    }

    /// What each transaction of a stored block did.
    pub fn outcomes(&self, block: &Block) -> Result<Vec<Outcome>> {
        if let Some(outcomes) = self.store.outcomes(block.header.height)? {
            return Ok(outcomes);
        }
        // Older programs did not store this, but also knew only transfers, which
        // always succeed
        let rules = self.spec.rules_at(block.header.slot);
        let gas = |tx: &Transaction| intrinsic_gas(rules, tx.encode().len());
        let outcomes = block.transactions.iter().map(gas).map(Outcome::plain);
        Ok(outcomes.collect())
    }

    /// The calls that a stored block has made by itself, if it has made any.
    pub fn automatic(&self, height: u64) -> Result<Option<Automatic>> {
        self.store.automatic(height)
    }

    /// Whether a block in `slot` is worth building even without transactions, because
    /// it would make a call by itself.
    pub fn has_due_calls(&self, slot: u64) -> Result<bool> {
        has_due_calls(&self.spec, &self.tip, &self.store, slot)
    }

    /// What a wallet needs for its next transaction, waiting ones included. Also counts
    /// private ones, so the answer is only for whoever has the key.
    pub fn pending(&self, address: Address) -> Result<Pending> {
        self.pending_before(address, None)
    }

    /// The same for everybody who asks. Says nothing about private transactions.
    pub fn public_pending(&self, address: Address) -> Result<Pending> {
        self.pending_before(address, self.mempool.first_private_of(address))
    }

    fn pending_before(&self, address: Address, nonce: Option<u64>) -> Result<Pending> {
        let ledger = self.ledger();
        let known = Known {
            nonce: ledger.account(address)?.nonce,
            key: ledger.public_key(address)?,
            sessions: ledger.sessions(address)?,
            time: self.genesis().slot_time(self.next_slot()),
        };
        Ok(self.mempool.pending(address, nonce, known))
    }

    /// Checks a transaction and queues it for the next block.
    pub fn submit(&mut self, tx: Transaction) -> Result<Hash, SubmitError> {
        self.check_waiting(&tx)?;
        let id = tx.body.id();
        self.mempool.insert(tx)?;
        Ok(id)
    }

    /// The same for a transaction that only validators may see (kips/kip-21.md). `own`
    /// tells whether this node has to bring it to them.
    pub fn submit_private(
        &mut self,
        tx: Transaction,
        until: u64,
        own: bool,
    ) -> Result<Hash, SubmitError> {
        // It would only wait, and nobody can make room for it by paying more
        if tx.body.max_fee_per_gas < self.base_fee() && !tx.body.action.is_free() {
            return Err(InvalidTransaction::FeeTooLow.into());
        }
        self.check_waiting(&tx)?;
        let id = tx.body.id();
        self.mempool
            .insert_private(tx, Private { id, until, own })?;
        Ok(id)
    }

    /// Everything about a new transaction apart from whether there is room for it.
    fn check_waiting(&self, tx: &Transaction) -> Result<(), SubmitError> {
        // First, before any work is spent on it
        if tx.encode().len() > MAX_TRANSACTION_LEN {
            return Err(PoolError::TooLong.into());
        }
        let body = &tx.body;
        let slot = self.next_slot();
        let rules = self.spec.rules_at(slot);
        let is_extended = self.spec.extended_at(slot);
        let mut gas = required_gas(rules, &body.action, tx.encode().len());
        if is_extended {
            gas += self.ledger().new_account_gas(body.sender, &body.action)?;
        }
        if gas > rules.gas_limit {
            return Err(SubmitError::TooLargeForBlock);
        }
        if body.gas_limit < gas {
            return Err(InvalidTransaction::GasLimitTooLow { required: gas }.into());
        }
        // Also a payment can run a contract, and would then need a larger block
        if body.gas_limit > rules.gas_limit {
            return Err(SubmitError::TooLargeForBlock);
        }
        if body.action.needs_contracts() {
            if !self.spec.contracts_at(slot) {
                return Err(InvalidTransaction::ContractsNotSupported.into());
            }
            if body.gas_limit > MAX_CALL_GAS && !is_extended {
                return Err(InvalidTransaction::GasLimitTooHigh.into());
            }
        }
        if let Action::Create { init_code, .. } = &body.action
            && init_code.len() > MAX_INIT_CODE_LEN
        {
            return Err(InvalidTransaction::CodeTooLarge.into());
        }

        let account = self.account(body.sender)?;
        let expected = account.nonce;
        if body.nonce < expected {
            return Err(InvalidTransaction::NonceTooLow { expected }.into());
        }
        let mut pending = self.pending_before(body.sender, Some(body.nonce))?;
        if body.nonce > pending.next_nonce {
            let expected = pending.next_nonce;
            return Err(InvalidTransaction::NonceTooHigh { expected }.into());
        }
        if body.max_fee_per_gas < rules.min_base_fee && !body.action.is_free() {
            return Err(InvalidTransaction::FeeTooLow.into());
        }
        let affordable = body
            .max_cost()
            .and_then(|cost| cost.checked_add(pending.reserved))
            .is_some_and(|total| total <= account.balance);
        if !affordable {
            return Err(InvalidTransaction::InsufficientBalance.into());
        }
        let sponsor_key = match body.action.sponsor() {
            Some(sponsor) => Some(self.sponsor_key(sponsor, tx)?),
            None => None,
        };
        let time = self.genesis().slot_time(slot);
        let session = pending.sessions.charge(tx, time);
        let session = session.map_err(InvalidTransaction::from)?;
        if let Action::Session(action) = &body.action {
            let result = pending.sessions.apply(body.nonce, time, action);
            result.map_err(InvalidTransaction::from)?;
        }
        let extended = is_extended.then_some(Extended {
            session: session.as_ref(),
            sponsor_key: sponsor_key.as_ref(),
        });
        tx.verify_with(self.genesis().chain_id, pending.key.as_ref(), extended)
            .map_err(InvalidTransaction::from)?;
        if let Action::Stake(action) = &body.action {
            let key = tx.public_key.as_ref().or(pending.key.as_ref());
            let sender = (body.sender, key);
            check_stake(&self.spec, &self.tip, &self.store, slot, sender, action)?;
        }
        Ok(())
    }

    /// The key of the account that pays for `tx`, if it can.
    fn sponsor_key(&self, sponsor: Address, tx: &Transaction) -> Result<PublicKey, SubmitError> {
        let body = &tx.body;
        let own = self.pending(sponsor)?;
        let others = self.mempool.promised(sponsor, (body.sender, body.nonce));
        let total =
            (body.max_fee()).and_then(|fee| fee.checked_add(own.reserved)?.checked_add(others));
        let balance = self.account(sponsor)?.balance;
        own.key
            .filter(|_| total.is_some_and(|total| total <= balance))
            .ok_or_else(|| InvalidTransaction::SponsorCannotPay.into())
    }

    /// Checks and stores the next block. The caller has to make sure that it is
    /// final, and that the certificate, if there is one, proves it.
    pub fn import(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
    ) -> Result<(), BlockError> {
        // A validator has already checked it when it was proposed. The candidate stays
        // if this is another copy, since the vote on it goes on
        let id = block.header.id();
        let checked = self.round.candidate(&id) == Some(block);
        let result = match checked.then(|| self.round.take_candidate(&id)).flatten() {
            Some((_, result)) => result,
            None => verify_block(&self.spec, &self.tip, &self.store, block)?,
        };
        self.append(block, certificate, result)?;
        Ok(())
    }

    pub(crate) fn append(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
        result: BlockResult,
    ) -> Result<()> {
        // Snapshots, which are kept afterwards, only need states that stay anyway
        let oldest = block.header.height.checked_sub(S::KEPT_STATES);
        self.store
            .append_and_prune(block, certificate, result, oldest)?;
        let parent = std::mem::replace(&mut self.tip, block.header.clone());
        self.follow_snapshots(&parent)?;
        let validators = validators_after(&self.spec, &self.tip, &self.store)?;
        self.follow_claim(block, &validators)?;
        self.start_round(validators);
        for tx in &block.transactions {
            self.mempool.advance(tx.body.sender, tx.body.nonce + 1);
        }
        self.recheck_waiting(block)
    }

    /// Drops waiting transactions that a new block has made invalid. Only a validator
    /// would notice them when it builds a block, and everybody else would pass them on.
    fn recheck_waiting(&mut self, block: &Block) -> Result<()> {
        let height = block.header.height;
        self.new_keys
            .retain(|_, since| *since + NEW_KEY_BLOCKS > height);
        let bodies = || block.transactions.iter().map(|tx| &tx.body);
        let rotated = bodies().filter(|body| matches!(body.action, Action::RotateKey { .. }));
        let rotated: BTreeSet<Address> = rotated.map(|body| body.sender).collect();
        self.new_keys
            .extend(rotated.iter().map(|who| (*who, height)));
        // Money only leaves accounts that have signed for it. Sessions also end by themselves
        let signers = bodies().flat_map(|body| [Some(body.sender), body.action.sponsor()]);
        let mut touched: BTreeSet<Address> = signers.flatten().collect();
        touched.extend(self.mempool.in_sessions());
        for address in touched {
            if rotated.contains(&address) {
                self.drop_old_signatures(address)?;
            }
            let ledger = self.ledger();
            let account = ledger.account(address)?;
            let known = Known {
                nonce: account.nonce,
                key: None,
                sessions: ledger.sessions(address)?,
                time: self.genesis().slot_time(self.next_slot()),
            };
            self.mempool.recheck(address, known, account.balance);
            let reserved = self.pending(address)?.reserved;
            let left = account.balance.checked_sub(reserved);
            let left = left.filter(|_| !rotated.contains(&address));
            self.mempool.recheck_sponsor(address, left);
        }
        Ok(())
    }

    /// Cuts the queue of an account with a new key at the first transaction that the old
    /// one has signed.
    fn drop_old_signatures(&mut self, sender: Address) -> Result<()> {
        let mut key = self.ledger().public_key(sender)?;
        let old = self.mempool.of(sender).find(|tx| {
            let id = tx.body.id();
            // Sessions are over, and the sponsor has its own key
            let (own, _) = tx.signature.clone().into_parts();
            let fits = key
                .as_ref()
                .is_some_and(|key| key.verify(Domain::Transaction, &id, &own).is_ok());
            if let Action::RotateKey { new_key } = &tx.body.action {
                key = Some(new_key.clone());
            }
            !fits && tx.signature.in_session().is_none()
        });
        if let Some(id) = old.map(|tx| tx.body.id()) {
            self.mempool.remove(&id);
        }
        Ok(())
    }

    /// Whether others may think that this account still has another key.
    pub(crate) fn has_new_key(&self, address: Address) -> bool {
        self.new_keys.contains_key(&address)
    }

    /// The newest block that comes with a proof, and that proof. Slightly older
    /// than the tip while the node catches up.
    pub fn certified_tip(&self) -> Result<Option<(Header, Certificate)>> {
        let tip = self.tip.height;
        // At least every sixteenth one is kept
        for height in (tip.saturating_sub(kisi_net::BATCH)..=tip).rev() {
            if let Some(certificate) = self.store.certificate(height)?
                && let Some(header) = self.store.header(height)?
            {
                return Ok(Some((header, certificate)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use kisi_core::{
        Rules, TransactionBody,
        wallet::{Account, SeedPhrase},
    };

    use super::*;
    use crate::RecentStore;

    /// The length comes first, so a transaction that has nothing else right either is
    /// refused for it.
    #[test]
    fn a_transaction_that_is_too_long_is_refused_before_anything_else() {
        let account = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 0);
        let genesis = Genesis {
            chain_id: 1,
            start_time: 0,
            rules: Rules::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![account.public_key()],
            balances: vec![],
            nonces: vec![],
        };
        let spec = ChainSpec::new(genesis, vec![]).unwrap();
        let store = RecentStore::load(account.address(), 10, Vec::new()).unwrap();
        let mut node = Node::with_store(spec, store).unwrap();
        let body = TransactionBody {
            chain_id: 2,
            nonce: 7,
            sender: account.address(),
            gas_limit: 29_000_000,
            max_fee_per_gas: Amount::ZERO,
            max_tip_per_gas: Amount::ZERO,
            action: Action::Call {
                to: account.address(),
                value: Amount::ZERO,
                input: vec![0; MAX_TRANSACTION_LEN],
            },
        };
        let refused = node.submit(account.sign(body, true, &[0; 32]));
        assert!(matches!(
            refused,
            Err(SubmitError::Pool(PoolError::TooLong))
        ));
    }

    /// It would only take the room of others until its time is over.
    #[test]
    fn a_private_transaction_pays_at_least_the_price_of_now() {
        let account = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 0);
        let genesis = Genesis {
            chain_id: 1,
            start_time: 0,
            rules: Rules::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![account.public_key()],
            balances: vec![(account.address(), Amount::ONE_KISI)],
            nonces: vec![],
        };
        let spec = ChainSpec::new(genesis, vec![]).unwrap();
        let store = RecentStore::load(account.address(), 10, Vec::new()).unwrap();
        let mut node = Node::with_store(spec, store).unwrap();
        let price = node.base_fee();
        node.tip.base_fee = price.checked_mul(4).unwrap();
        assert!(node.base_fee() > price);
        let tx = |max_fee_per_gas| {
            let body = TransactionBody {
                chain_id: 1,
                nonce: 0,
                sender: account.address(),
                gas_limit: 2_000_000,
                max_fee_per_gas,
                max_tip_per_gas: Amount::ZERO,
                action: Action::Call {
                    to: account.address(),
                    value: Amount::ZERO,
                    input: Vec::new(),
                },
            };
            account.sign(body, true, &[0; 32])
        };
        let refused = node.submit_private(tx(price), 10, true);
        let Err(SubmitError::Invalid(InvalidTransaction::FeeTooLow)) = refused else {
            panic!("{refused:?}");
        };
        node.submit_private(tx(node.base_fee()), 10, true).unwrap();
    }
}
