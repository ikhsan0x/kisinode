use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount, Transaction,
    crypto::{Hash, MlDsa44, Signature, SignatureScheme, tagged_hash},
    merkle::merkle_root,
};

/// Summary of a block. Light nodes follow only these.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Header {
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
    pub proposer: Address,
    pub gas_used: u64,
    /// Price per gas that every transaction in this block had to pay.
    pub base_fee: Amount,
}

/// Encoded size of a [`Header`].
pub const HEADER_LEN: usize = 8 + 8 + 4 * 32 + Address::LEN + 8 + 16;

/// Bytes of a block that are not transactions: header, number of transactions
/// and signature.
pub const BLOCK_OVERHEAD: usize = HEADER_LEN + 4 + 1 + MlDsa44::SIGNATURE_LEN;

impl Header {
    /// Identifies the block, and is what the proposer signs.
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Block {
    pub header: Header,
    pub transactions: Vec<Transaction>,
    pub signature: Signature,
}

pub(crate) fn transactions_root(transactions: &[Transaction]) -> Hash {
    let ids: Vec<Hash> = transactions.iter().map(|tx| tx.body.id()).collect();
    merkle_root(&ids)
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
