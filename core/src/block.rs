use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount, Transaction,
    crypto::{Hash, tagged_hash},
    evm::Receipt,
    merkle::merkle_root,
};

/// Summary of a block. Light nodes follow only these.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Header {
    /// Version of the rules that this block follows. A node that only knows
    /// earlier ones has to be updated.
    pub version: u32,
    /// Number of blocks before this one.
    pub height: u64,
    /// Position in time. Slots without transactions are skipped, so this grows
    /// faster than the height.
    pub slot: u64,
    /// Id of the previous header. Block 0 names the hash of the genesis instead.
    pub parent: Hash,
    /// State after this block.
    pub state_root: Hash,
    /// Merkle root of the transaction ids.
    pub transactions_root: Hash,
    /// Merkle root of the witnesses. Separate, because those get pruned.
    pub witness_root: Hash,
    /// Merkle root of the [`crate::evm::Receipt`]s. All zero until contracts
    /// exist, because a transfer in a block always succeeds.
    pub results_root: Hash,
    /// Identifies the validators that decide on this block, see
    /// [`crate::ValidatorSet::root`].
    pub validators_root: Hash,
    /// The validator that built the block. Another one may have proposed it again
    /// later.
    pub proposer: Address,
    pub gas_used: u64,
    /// Price per gas that every transaction in this block had to pay.
    pub base_fee: Amount,
}

/// Encoded size of a [`Header`].
pub const HEADER_LEN: usize = 4 + 8 + 8 + 6 * 32 + Address::LEN + 8 + 16;

/// Bytes of a block that are not transactions: header and number of transactions.
pub const BLOCK_OVERHEAD: usize = HEADER_LEN + 4;

impl Header {
    /// Identifies the block, and is what the validators sign.
    pub fn id(&self) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/block-id", &[&encoded])
    }

    /// Whether these are exactly the transactions of this block, signatures
    /// included.
    pub fn commits_to(&self, transactions: &[Transaction]) -> bool {
        self.transactions_root == transactions_root(transactions)
            && self.witness_root == witness_root(transactions)
    }
}

/// Carries no signature. A [`crate::consensus::Certificate`] proves that the
/// validators have accepted it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Block {
    pub header: Header,
    pub transactions: Vec<Transaction>,
}

pub(crate) fn transactions_root(transactions: &[Transaction]) -> Hash {
    let ids: Vec<Hash> = transactions.iter().map(|tx| tx.body.id()).collect();
    merkle_root(&ids)
}

pub(crate) fn results_root<'a>(receipts: impl Iterator<Item = &'a Receipt>) -> Hash {
    let hashes: Vec<Hash> = receipts.map(Receipt::hash).collect();
    merkle_root(&hashes)
}

pub(crate) fn witness_root(transactions: &[Transaction]) -> Hash {
    let witnesses: Vec<Hash> = transactions
        .iter()
        .map(|tx| {
            let witness = borsh::to_vec(&(&tx.public_key, &tx.signature))
                .expect("writing to a Vec cannot fail");
            tagged_hash("KISI-v1/witness", &[&witness])
        })
        .collect();
    merkle_root(&witnesses)
}
