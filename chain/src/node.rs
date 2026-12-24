use anyhow::{Context, Result, ensure};
use kisi_consensus::Memory;
use kisi_core::{
    Address, Amount, ChainSpec, Genesis, Transaction,
    block::{Block, Header},
    consensus::Certificate,
    crypto::Hash,
    ledger::{
        BlockError, InvalidTransaction, Ledger, genesis_block, intrinsic_gas, next_base_fee,
        verify_block,
    },
    state::{Account, StateUpdate},
};
use kisi_net::Message;

use crate::{
    Fault, Storage,
    mempool::{Mempool, Pending, PoolError},
    round::{Round, Signer},
};

/// The chain of one node together with the transactions waiting for a block.
pub struct Node<S> {
    pub(crate) spec: ChainSpec,
    pub(crate) store: S,
    pub(crate) tip: Header,
    pub(crate) mempool: Mempool,
    /// The vote on the block after the tip.
    pub(crate) round: Round,
    /// Set if this node is a validator.
    pub(crate) signer: Option<Signer>,
    /// Own votes and proposals that the network has to send.
    pub(crate) outbox: Vec<Message>,
    pub(crate) faults: Vec<Fault>,
    pub(crate) outdated: bool,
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
        Ok(Self {
            round: Round::new(&spec, &tip, None, tip.slot, Memory::default()),
            spec,
            store,
            tip,
            mempool: Mempool::default(),
            signer: None,
            outbox: Vec::new(),
            faults: Vec::new(),
            outdated: false,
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
        next_base_fee(&self.spec, &self.tip, self.tip.slot + 1)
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
        let rules = self.spec.rules_at(self.tip.slot + 1);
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
        tx.verify(self.genesis().chain_id, pending.key.as_ref())
            .map_err(InvalidTransaction::from)?;

        let id = body.id();
        self.mempool.insert(tx)?;
        Ok(id)
    }

    /// Checks and stores the next block. The caller has to make sure that it is
    /// final, and that the certificate, if there is one, proves it.
    pub fn import(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
    ) -> Result<(), BlockError> {
        // A validator has already checked it when it was proposed
        let update = match self.round.take_candidate(&block.header.id()) {
            Some((candidate, update)) if candidate == *block => update,
            _ => verify_block(&self.spec, &self.tip, &self.store, block)?,
        };
        self.append(block, certificate, update)?;
        Ok(())
    }

    pub(crate) fn append(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
        update: StateUpdate,
    ) -> Result<()> {
        self.store.append(block, certificate, update)?;
        self.tip = block.header.clone();
        let (signer, slot) = (self.signer.as_ref(), self.round.slot());
        self.round = Round::new(&self.spec, &self.tip, signer, slot, Memory::default());
        for tx in &block.transactions {
            self.mempool.advance(tx.body.sender, tx.body.nonce + 1);
        }
        if let Some(oldest) = self.tip.height.checked_sub(S::KEPT_STATES) {
            self.store.prune_state(oldest)?;
        }
        Ok(())
    }

    /// The newest block that comes with a proof, and that proof. Slightly older
    /// than the tip while the node catches up.
    pub fn certified_tip(&self) -> Result<Option<(Header, Certificate)>> {
        let tip = self.tip.height;
        for height in [tip, tip - tip % kisi_net::BATCH] {
            if let Some(certificate) = self.store.certificate(height)?
                && let Some(header) = self.store.header(height)?
            {
                return Ok(Some((header, certificate)));
            }
        }
        Ok(None)
    }
}
