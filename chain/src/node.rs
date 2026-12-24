use anyhow::{Context, Result, ensure};
use kisi_core::{
    Address, Amount, Genesis, Transaction,
    block::{Block, Header},
    crypto::{Hash, SecretKey},
    ledger::{
        BlockError, InvalidTransaction, Ledger, genesis_block, intrinsic_gas, next_base_fee,
        propose_block, verify_block,
    },
    state::Account,
};

use crate::{
    Storage,
    mempool::{Mempool, Pending, PoolError},
};

/// Blocks whose state stays available. Phase 4 needs it to switch between
/// branches that are not final yet.
const KEPT_STATES: u64 = 1_000;

/// The chain of one node together with the transactions waiting for a block.
pub struct Node<S> {
    genesis: Genesis,
    store: S,
    tip: Header,
    mempool: Mempool,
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

impl<S: Storage> Node<S> {
    /// Continues the chain in `store`, or starts it with block 0.
    pub fn with_store(genesis: Genesis, mut store: S) -> Result<Self> {
        genesis.check()?;
        let tip = match store.tip()? {
            Some(tip) => {
                let first = store.header(0)?.context("block 0 is missing")?;
                ensure!(
                    first.parent == genesis.hash(),
                    "the stored chain belongs to another genesis"
                );
                ensure!(
                    Ledger::at(&tip, &store).state_root()? == tip.state_root,
                    "the stored state does not match the newest block"
                );
                tip
            }
            None => {
                let (header, update) = genesis_block(&genesis, &store)?;
                store.append_genesis(&header, update)?;
                header
            }
        };
        Ok(Self {
            genesis,
            store,
            tip,
            mempool: Mempool::default(),
        })
    }

    pub fn genesis(&self) -> &Genesis {
        &self.genesis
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

    pub fn waiting(&self) -> usize {
        self.mempool.len()
    }

    pub(crate) fn mempool(&mut self) -> &mut Mempool {
        &mut self.mempool
    }

    /// Earlier transactions of a sender come before later ones.
    pub fn waiting_ids(&self) -> Vec<Hash> {
        self.mempool.ids_in_order()
    }

    /// A transaction that waits for a block.
    pub fn waiting_transaction(&self, id: &Hash) -> Option<&Transaction> {
        self.mempool.get(id)
    }

    /// Lowest base fee that the next block can have.
    pub fn base_fee(&self) -> Amount {
        next_base_fee(&self.genesis, &self.tip, self.tip.slot + 1)
    }

    pub fn account(&self, address: Address) -> Result<Account> {
        Ledger::at(&self.tip, &self.store).account(address)
    }

    /// What a wallet needs for its next transaction, waiting ones included.
    pub fn pending(&self, address: Address) -> Result<Pending> {
        self.pending_before(address, None)
    }

    fn pending_before(&self, address: Address, nonce: Option<u64>) -> Result<Pending> {
        let ledger = Ledger::at(&self.tip, &self.store);
        let ledger_nonce = ledger.account(address)?.nonce;
        let key = ledger.public_key(address)?;
        Ok(self.mempool.pending(address, nonce, ledger_nonce, key))
    }

    /// Checks a transaction and queues it for the next block.
    pub fn submit(&mut self, tx: Transaction) -> Result<Hash, SubmitError> {
        let body = &tx.body;
        let rules = &self.genesis.rules;
        let gas = intrinsic_gas(rules, tx.encode().len());
        if gas > rules.gas_limit {
            return Err(SubmitError::TooLargeForBlock);
        }
        if body.gas_limit < gas {
            return Err(InvalidTransaction::GasLimitTooLow { required: gas }.into());
        }

        let account = self.account(body.sender)?;
        let expected = account.nonce;
        if body.nonce < expected {
            return Err(InvalidTransaction::NonceTooLow { expected }.into());
        }
        let pending = self.pending_before(body.sender, Some(body.nonce))?;
        if body.nonce > pending.next_nonce {
            let expected = pending.next_nonce;
            return Err(InvalidTransaction::NonceTooHigh { expected }.into());
        }
        if body.max_fee_per_gas < rules.min_base_fee {
            return Err(InvalidTransaction::FeeTooLow.into());
        }
        let affordable = body
            .max_cost()
            .and_then(|cost| cost.checked_add(pending.reserved))
            .is_some_and(|total| total <= account.balance);
        if !affordable {
            return Err(InvalidTransaction::InsufficientBalance.into());
        }
        if !body.action.is_supported() {
            return Err(InvalidTransaction::ContractsNotSupported.into());
        }
        tx.verify(self.genesis.chain_id, pending.key.as_ref())
            .map_err(InvalidTransaction::from)?;

        let id = body.id();
        self.mempool.insert(tx)?;
        Ok(id)
    }

    /// Produces, stores and returns the block for `slot`.
    ///
    /// Returns `None` if there is nothing to include, if the slot has already
    /// passed, or if it is another validator's turn.
    /// `randomness` must never be used twice.
    pub fn produce(
        &mut self,
        slot: u64,
        key: &SecretKey,
        randomness: &[u8; 32],
    ) -> Result<Option<Block>> {
        let my_turn = *self.genesis.proposer(slot) == key.public_key();
        if !my_turn || slot <= self.tip.slot || self.mempool.len() == 0 {
            return Ok(None);
        }
        let candidates = self
            .mempool
            .best(next_base_fee(&self.genesis, &self.tip, slot));
        let proposal = propose_block(&self.genesis, &self.tip, &self.store, slot, candidates)?;
        for (id, _) in &proposal.rejected {
            self.mempool.remove(id);
        }
        if proposal.transactions.is_empty() {
            return Ok(None);
        }
        let (block, update) = proposal.sign(key, randomness);
        // Stored before anyone else can see it. A validator that forgets its last
        // block could sign a second one for the same slot, which looks like fraud
        self.append(&block, update)?;
        Ok(Some(block))
    }

    /// Checks and stores a block that another node produced. The caller has to
    /// make sure that it is not from the future.
    pub fn import(&mut self, block: &Block) -> Result<(), BlockError> {
        let update = verify_block(&self.genesis, &self.tip, &self.store, block)?;
        self.append(block, update)?;
        Ok(())
    }

    fn append(&mut self, block: &Block, update: kisi_core::state::StateUpdate) -> Result<()> {
        self.store.append(block, update)?;
        self.tip = block.header.clone();
        for tx in &block.transactions {
            self.mempool.advance(tx.body.sender, tx.body.nonce + 1);
        }
        if let Some(oldest) = self.tip.height.checked_sub(KEPT_STATES) {
            self.store.prune_state(oldest)?;
        }
        Ok(())
    }
}
