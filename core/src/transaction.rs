use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount,
    crypto::{CryptoError, Domain, Hash, PublicKey, SecretKey, Signature, tagged_hash},
    staking::StakeAction,
};

/// Largest encoded transaction. Leaves room for the biggest contract the EVM
/// can deploy (49,152 bytes, EIP-3860) plus a key and a signature.
pub const MAX_TRANSACTION_LEN: usize = 64 * 1024;

/// What a transaction does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Action {
    /// Sends `value`, and runs the contract at `to` if there is one.
    Call {
        to: Address,
        value: Amount,
        input: Vec<u8>,
    } = 0,
    /// Deploys a contract.
    Create { value: Amount, init_code: Vec<u8> } = 1,
    /// Replaces the key of the sender. The address stays the same.
    RotateKey { new_key: PublicKey } = 2,
    /// Becomes a validator, trusts others with money, and more. Exists from a
    /// certain upgrade on.
    Stake(StakeAction) = 3,
}

impl Action {
    pub fn value(&self) -> Amount {
        match self {
            Self::Call { value, .. } | Self::Create { value, .. } => *value,
            Self::RotateKey { .. } => Amount::ZERO,
            Self::Stake(action) => action.value(),
        }
    }

    /// Whether this can only make sense for contracts, which exist from a certain
    /// upgrade on.
    pub fn needs_contracts(&self) -> bool {
        match self {
            Self::Call { input, .. } => !input.is_empty(),
            Self::Create { .. } => true,
            Self::RotateKey { .. } | Self::Stake(_) => false,
        }
    }

    /// Whether the fee is zero, whatever the transaction offers.
    pub fn is_free(&self) -> bool {
        matches!(self, Self::Stake(action) if action.is_free())
    }
}

/// The part of a transaction that is signed and kept forever.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct TransactionBody {
    /// Keeps a transaction from being replayed on another network.
    pub chain_id: u64,
    /// Number of earlier transactions by this sender. Prevents replays here.
    pub nonce: u64,
    pub sender: Address,
    pub gas_limit: u64,
    /// Highest total price per unit of gas, including the tip.
    pub max_fee_per_gas: Amount,
    /// Highest part of that price that goes to the block proposer.
    pub max_tip_per_gas: Amount,
    pub action: Action,
}

impl TransactionBody {
    /// Identifies the transaction, and is what the sender signs.
    ///
    /// It does not cover the witness, so nodes that have pruned signatures can
    /// still recompute it.
    pub fn id(&self) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/tx-id", &[&encoded])
    }

    /// The most this transaction can take from the sender, or `None` if that
    /// is more than any account could hold.
    pub fn max_cost(&self) -> Option<Amount> {
        self.max_fee_per_gas
            .checked_mul(self.gas_limit)?
            .checked_add(self.action.value())
    }
}

/// A signed transaction. The witness can be pruned once the block is final.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Transaction {
    pub body: TransactionBody,
    /// Present only in the first transaction of an account. The ledger stores it.
    pub public_key: Option<PublicKey>,
    pub signature: Signature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TransactionError {
    #[error("the transaction is larger than the limit")]
    TooLarge,
    #[error("the bytes are not a transaction")]
    Malformed,
    #[error("the transaction is for another network")]
    WrongChain,
    #[error("the tip is higher than the total fee")]
    TipAboveFee,
    #[error("the total cost is impossibly high")]
    CostOverflow,
    #[error("the first transaction of an account must include its public key")]
    MissingPublicKey,
    #[error("the public key is already known and must be left out")]
    RedundantPublicKey,
    #[error("the public key does not belong to the sender")]
    WrongPublicKey,
    #[error(transparent)]
    Signature(#[from] CryptoError),
}

impl Transaction {
    /// Signs `body`. Set `first` if the ledger does not know the key yet.
    pub fn sign(
        body: TransactionBody,
        key: &SecretKey,
        first: bool,
        randomness: &[u8; 32],
    ) -> Self {
        Self {
            public_key: first.then(|| key.public_key()),
            signature: key.sign(Domain::Transaction, &body.id(), randomness),
            body,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        borsh::to_vec(self).expect("writing to a Vec cannot fail")
    }

    /// Decodes untrusted bytes. Every transaction has exactly one encoding.
    pub fn decode(bytes: &[u8]) -> Result<Self, TransactionError> {
        if bytes.len() > MAX_TRANSACTION_LEN {
            return Err(TransactionError::TooLarge);
        }
        borsh::from_slice(bytes).map_err(|_| TransactionError::Malformed)
    }

    /// Checks everything that does not depend on balances or nonces.
    ///
    /// `known_key` is the key that the ledger has stored for the sender. The key
    /// must be included exactly when there is none: otherwise anyone could
    /// change the size of someone else's transaction by adding it.
    pub fn verify(
        &self,
        chain_id: u64,
        known_key: Option<&PublicKey>,
    ) -> Result<(), TransactionError> {
        let body = &self.body;
        // The cheap checks come first, so that garbage costs a node little
        if body.chain_id != chain_id {
            return Err(TransactionError::WrongChain);
        }
        if body.max_tip_per_gas > body.max_fee_per_gas {
            return Err(TransactionError::TipAboveFee);
        }
        body.max_cost().ok_or(TransactionError::CostOverflow)?;

        let key = match (known_key, &self.public_key) {
            (Some(_), Some(_)) => return Err(TransactionError::RedundantPublicKey),
            (None, None) => return Err(TransactionError::MissingPublicKey),
            (Some(known), None) => known,
            (None, Some(new)) if Address::from_first_key(new) == body.sender => new,
            (None, Some(_)) => return Err(TransactionError::WrongPublicKey),
        };
        key.verify(Domain::Transaction, &body.id(), &self.signature)?;
        Ok(())
    }
}
