use anyhow::Result;
use kisi_core::{
    Transaction,
    block::{Block, Header},
    crypto::{Hash, Signature},
    ledger::{BlockError, InvalidTransaction, verify_header, verify_proposer},
};
use kisi_net::{Chain, ImportError, TransactionVerdict};

use crate::{Node, Storage, SubmitError};

/// A node at one moment in time, as the network engine sees it.
pub struct ChainView<'a, S> {
    node: &'a mut Node<S>,
    /// Unix time in seconds.
    now: u64,
}

impl<'a, S: Storage> ChainView<'a, S> {
    /// `now` is the Unix time in seconds.
    pub fn at(node: &'a mut Node<S>, now: u64) -> Self {
        Self { node, now }
    }

    fn check_time(&self, header: &Header) -> Result<(), ImportError> {
        // One slot of tolerance, since no two clocks agree exactly
        let current = self.node.genesis().slot_at(self.now).unwrap_or(0);
        if header.slot > current + 1 {
            return Err(ImportError::Invalid("block from the future".into()));
        }
        Ok(())
    }
}

fn import_error(error: BlockError) -> ImportError {
    match error {
        BlockError::Storage(error) => ImportError::Storage(error),
        BlockError::WrongParent => ImportError::OtherBranch,
        error => ImportError::Invalid(error.to_string()),
    }
}

impl<S: Storage> Chain for ChainView<'_, S> {
    fn genesis(&self) -> Hash {
        self.node.genesis().hash()
    }

    fn tip(&self) -> &Header {
        self.node.tip()
    }

    fn block(&self, height: u64) -> Result<Option<Block>> {
        if height > self.node.tip().height {
            return Ok(None);
        }
        self.node.store().block(height)
    }

    fn first_block(&self) -> Result<u64> {
        self.node.store().first_block()
    }

    fn signed_tip(&self) -> Result<Option<(Header, Signature)>> {
        let tip = self.node.tip();
        let signature = self.node.store().signature(tip.height)?;
        Ok(signature.map(|signature| (tip.clone(), signature)))
    }

    fn check_signature(&self, header: &Header, signature: &Signature) -> Result<(), ImportError> {
        self.check_time(header)?;
        verify_proposer(self.node.genesis(), header, signature).map_err(import_error)
    }

    fn check_header(&self, header: &Header, signature: &Signature) -> Result<(), ImportError> {
        self.check_time(header)?;
        let node = &self.node;
        verify_header(node.genesis(), node.tip(), header, signature).map_err(import_error)
    }

    fn import(&mut self, block: &Block) -> Result<(), ImportError> {
        self.check_time(&block.header)?;
        self.node.import(block).map_err(import_error)
    }

    fn waiting(&self, id: &Hash) -> Option<&Transaction> {
        self.node.waiting_transaction(id)
    }

    fn waiting_ids(&self) -> Vec<Hash> {
        self.node.waiting_ids()
    }

    fn take_new_transactions(&mut self) -> Vec<Hash> {
        self.node.mempool().take_new()
    }

    fn submit(&mut self, tx: Transaction) -> Result<TransactionVerdict> {
        use InvalidTransaction as Invalid;
        match self.node.submit(tx) {
            Ok(_) => Ok(TransactionVerdict::Accepted),
            Err(SubmitError::Invalid(Invalid::NonceTooHigh { .. })) => {
                Ok(TransactionVerdict::TooEarly)
            }
            // Happens to honest nodes that are a block ahead or behind
            Err(SubmitError::Invalid(
                Invalid::NonceTooLow { .. } | Invalid::InsufficientBalance,
            ))
            | Err(SubmitError::Pool(_)) => Ok(TransactionVerdict::NotNeeded),
            Err(SubmitError::Invalid(_) | SubmitError::TooLargeForBlock) => {
                Ok(TransactionVerdict::Invalid)
            }
            Err(SubmitError::Storage(error)) => Err(error),
        }
    }
}
