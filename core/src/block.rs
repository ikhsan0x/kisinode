use std::io;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount, Transaction,
    crypto::{Hash, tagged_hash},
    evm::Receipt,
    genesis::EXTENDED_VERSION,
    merkle::merkle_root,
    randomness::Random,
};

/// Summary of a block. Light nodes follow only these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Version of the rules that this block follows. A node that only knows
    /// earlier ones has to be updated. One bit of it says whether `random` is there.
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
    /// All zero, and not a part of the encoding, before the upgrade that brought it.
    pub random: Random,
}

/// Encoded size of a [`Header`] without random numbers.
pub const HEADER_LEN: usize = 4 + 8 + 8 + 6 * 32 + Address::LEN + 8 + 16;
/// Additional size with them.
const RANDOM_LEN: usize = 2 * 32;
/// Enough for any header.
pub const MAX_HEADER_LEN: usize = HEADER_LEN + RANDOM_LEN;

/// Bytes of a block that are not transactions: header and number of transactions.
pub const BLOCK_OVERHEAD: usize = HEADER_LEN + 4;

/// [`BLOCK_OVERHEAD`] for a block with this [`Header::version`].
pub fn block_overhead(version: u32) -> usize {
    let has_random = version & EXTENDED_VERSION != 0;
    BLOCK_OVERHEAD + if has_random { RANDOM_LEN } else { 0 }
}

/// Everything about a header that has always been there, in the order of the encoding.
type OldFields = (
    (u32, u64, u64, Hash, Hash, Hash),
    (Hash, Hash, Hash, Address, u64, Amount),
);

impl BorshSerialize for Header {
    fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
        let old: OldFields = (
            (
                self.version,
                self.height,
                self.slot,
                self.parent,
                self.state_root,
                self.transactions_root,
            ),
            (
                self.witness_root,
                self.results_root,
                self.validators_root,
                self.proposer,
                self.gas_used,
                self.base_fee,
            ),
        );
        old.serialize(writer)?;
        if self.has_random() {
            self.random.serialize(writer)?;
        }
        Ok(())
    }
}

impl BorshDeserialize for Header {
    fn deserialize_reader<R: io::Read>(reader: &mut R) -> io::Result<Self> {
        let (
            (version, height, slot, parent, state_root, transactions_root),
            (witness_root, results_root, validators_root, proposer, gas_used, base_fee),
        ) = OldFields::deserialize_reader(reader)?;
        let mut header = Self {
            version,
            height,
            slot,
            parent,
            state_root,
            transactions_root,
            witness_root,
            results_root,
            validators_root,
            proposer,
            gas_used,
            base_fee,
            random: Random::default(),
        };
        if header.has_random() {
            header.random = Random::deserialize_reader(reader)?;
        }
        Ok(header)
    }
}

impl Header {
    /// Identifies the block, and is what the validators sign.
    pub fn id(&self) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/block-id", &[&encoded])
    }

    /// Whether this header is from after the upgrade that brought random numbers.
    pub fn has_random(&self) -> bool {
        self.version & EXTENDED_VERSION != 0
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
