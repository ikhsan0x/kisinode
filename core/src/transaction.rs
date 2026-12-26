use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount,
    crypto::{
        CryptoError, Domain, Hash, OneTimeKeys, PublicKey, SecretKey, Signature, tagged_hash,
    },
    session::{Session, SessionAction},
    staking::StakeAction,
};

/// Largest encoded transaction. Leaves room for the biggest contract the EVM
/// can deploy (49,152 bytes, EIP-3860) plus a key and a signature.
pub const MAX_TRANSACTION_LEN: usize = 64 * 1024;

/// Steps that one transaction can have.
pub const MAX_STEPS: usize = 16;

/// One of several things that a transaction does, like [`Action::Call`].
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Step {
    pub to: Address,
    pub value: Amount,
    pub input: Vec<u8>,
}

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
    /// Several calls with one signature. Either all of them succeed, or none has any
    /// effect. This and what follows exists from a certain upgrade on.
    Batch { steps: Vec<Step> } = 4,
    /// The same, but `sponsor` pays the fee and has to sign too.
    Sponsored { sponsor: Address, steps: Vec<Step> } = 5,
    /// Allows small signatures for a while.
    Session(SessionAction) = 6,
}

impl Action {
    pub fn value(&self) -> Amount {
        match self {
            Self::Call { value, .. } | Self::Create { value, .. } => *value,
            Self::RotateKey { .. } | Self::Session(_) => Amount::ZERO,
            Self::Stake(action) => action.value(),
            Self::Batch { steps } | Self::Sponsored { steps, .. } => {
                // No account can hold more than u128::MAX, so nobody can afford that
                let units = steps.iter().map(|step| step.value.units());
                Amount::from_units(units.fold(0, u128::saturating_add))
            }
        }
    }

    /// Whether this can only make sense for contracts, which exist from a certain
    /// upgrade on.
    pub fn needs_contracts(&self) -> bool {
        match self {
            Self::Call { input, .. } => !input.is_empty(),
            Self::Create { .. } | Self::Batch { .. } | Self::Sponsored { .. } => true,
            Self::RotateKey { .. } | Self::Stake(_) | Self::Session(_) => false,
        }
    }

    /// Whether this only exists from the upgrade with batches and sessions on.
    pub fn is_extended(&self) -> bool {
        match self {
            Self::Call { .. } | Self::Create { .. } | Self::RotateKey { .. } => false,
            Self::Stake(action) => action.is_extended(),
            Self::Batch { .. } | Self::Sponsored { .. } | Self::Session(_) => true,
        }
    }

    /// Who pays the fee, if it is not the sender.
    pub fn sponsor(&self) -> Option<Address> {
        match self {
            Self::Sponsored { sponsor, .. } => Some(*sponsor),
            _ => None,
        }
    }

    /// The calls of a batch, or the only one. `None` if it does something else.
    pub fn to_steps(&self) -> Option<Vec<Step>> {
        match self {
            Self::Call { to, value, input } => Some(vec![Step {
                to: *to,
                value: *value,
                input: input.clone(),
            }]),
            _ => self.steps().map(Vec::from),
        }
    }

    /// The calls of a batch.
    pub fn steps(&self) -> Option<&[Step]> {
        match self {
            Self::Batch { steps } | Self::Sponsored { steps, .. } => Some(steps),
            _ => None,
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

    /// The highest possible fee, or `None` if that is more than any account could
    /// hold.
    pub fn max_fee(&self) -> Option<Amount> {
        self.max_fee_per_gas.checked_mul(self.gas_limit)
    }

    /// The most this transaction can take from the sender, or `None` if that
    /// is more than any account could hold.
    pub fn max_cost(&self) -> Option<Amount> {
        match self.action.sponsor() {
            Some(_) => Some(self.action.value()),
            None => self.max_fee()?.checked_add(self.action.value()),
        }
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

/// What the ledger knows about a transaction besides the key of its sender.
#[derive(Clone, Copy, Default)]
pub struct Extended<'a> {
    /// The session that the signature belongs to.
    pub session: Option<&'a Session>,
    /// Key of the account that pays the fee, if it is not the sender.
    pub sponsor_key: Option<&'a PublicKey>,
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
    #[error("batches, sponsors and sessions are not supported yet")]
    NotSupported,
    #[error("a transaction has 1 to {MAX_STEPS} steps")]
    WrongSteps,
    #[error("the transaction needs the signature of its sponsor, and nobody else's")]
    WrongSponsor,
    #[error("the signature belongs to a session, which is not open")]
    NoSession,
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

    /// Signs `body` with a key of a session. The number of the transaction decides
    /// which one. **Never sign two transactions with the same number.** `None` if the
    /// session, which transaction `opened` has begun, has no key for it.
    pub fn sign_in_session(body: TransactionBody, keys: &OneTimeKeys, opened: u64) -> Option<Self> {
        let index = body.nonce.checked_sub(opened)?.checked_sub(1)?;
        let index = u8::try_from(index).ok()?;
        Some(Self {
            public_key: None,
            signature: Signature::Session(Box::new(keys.sign(index, &body.id()))),
            body,
        })
    }

    /// Agrees to pay the fee as the sponsor. `None` if that was not asked for.
    pub fn sign_as_sponsor(self, key: &SecretKey, randomness: &[u8; 32]) -> Option<Self> {
        self.body.action.sponsor()?;
        let own = key.sign(Domain::Sponsor, &self.body.id(), randomness);
        Some(Self {
            signature: self.signature.with_sponsor(own)?,
            ..self
        })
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
        self.verify_with(chain_id, known_key, None)
    }

    /// The same, but `extended` allows batches, sponsors and sessions.
    pub fn verify_with(
        &self,
        chain_id: u64,
        known_key: Option<&PublicKey>,
        extended: Option<Extended<'_>>,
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
        body.max_fee().ok_or(TransactionError::CostOverflow)?;
        let Some(Extended {
            session,
            sponsor_key,
        }) = extended
        else {
            let old = !body.action.is_extended() && matches!(self.signature, Signature::MlDsa44(_));
            if !old {
                return Err(TransactionError::NotSupported);
            }
            return self.verify_sender(&self.signature, known_key);
        };
        if let Some(steps) = body.action.steps()
            && !(1..=MAX_STEPS).contains(&steps.len())
        {
            return Err(TransactionError::WrongSteps);
        }

        let (own, sponsor) = match &self.signature {
            Signature::Sponsored { .. } => self.signature.clone().into_parts(),
            own => (own.clone(), None),
        };
        match (body.action.sponsor(), sponsor) {
            (None, None) => {}
            (Some(address), Some(signature)) if address != body.sender => {
                let key = sponsor_key.ok_or(TransactionError::WrongSponsor)?;
                key.verify(Domain::Sponsor, &body.id(), &signature)?;
            }
            _ => return Err(TransactionError::WrongSponsor),
        }
        let Signature::Session(own) = own else {
            return self.verify_sender(&own, known_key);
        };
        // An account without a key has never opened a session
        if self.public_key.is_some() {
            return Err(TransactionError::RedundantPublicKey);
        }
        let session = session.ok_or(TransactionError::NoSession)?;
        let owner = body.sender.as_bytes();
        own.verify(session.root(), owner, session.number, &body.id())?;
        Ok(())
    }

    /// Checks the signature with the key of the account.
    fn verify_sender(
        &self,
        signature: &Signature,
        known_key: Option<&PublicKey>,
    ) -> Result<(), TransactionError> {
        let body = &self.body;

        let key = match (known_key, &self.public_key) {
            (Some(_), Some(_)) => return Err(TransactionError::RedundantPublicKey),
            (None, None) => return Err(TransactionError::MissingPublicKey),
            (Some(known), None) => known,
            (None, Some(new)) if Address::from_first_key(new) == body.sender => new,
            (None, Some(_)) => return Err(TransactionError::WrongPublicKey),
        };
        key.verify(Domain::Transaction, &body.id(), signature)?;
        Ok(())
    }
}
