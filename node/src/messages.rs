//! Error messages for users. The errors themselves are written for developers.

use kisi_chain::{PoolError, SubmitError};
use kisi_core::{
    AddressError, AmountError, TransactionError,
    evm::{MAX_CALL_GAS, MAX_INIT_CODE_LEN},
    ledger::InvalidTransaction,
    session::{MAX_SESSIONS, MAX_TARGETS, SessionError},
    staking::{MAX_CANDIDATES, MAX_COMMISSION, MAX_ENTRIES, MIN_DELEGATION, StakeError},
};

pub trait Explain {
    fn explain(&self) -> String;
}

impl Explain for SubmitError {
    fn explain(&self) -> String {
        match self {
            Self::Invalid(error) => error.explain(),
            Self::TooLargeForBlock => "The transaction is too large for one block.".into(),
            Self::Pool(error) => error.explain(),
            Self::Storage(_) => "The node could not read its own data.".into(),
        }
    }
}

impl Explain for InvalidTransaction {
    fn explain(&self) -> String {
        match self {
            Self::Malformed(error) => error.explain(),
            Self::NonceTooLow { expected } => {
                format!("This nonce was used before. The next one is {expected}.")
            }
            Self::NonceTooHigh { expected } => {
                format!("An earlier transaction is still missing. The next nonce is {expected}.")
            }
            Self::InsufficientBalance => {
                "The balance does not cover the amount and the highest fee.".into()
            }
            Self::GasLimitTooLow { required } => {
                format!("The gas limit is too low. At least {required} is needed.")
            }
            Self::FeeTooLow => "The fee is below the current base fee.".into(),
            Self::ContractsNotSupported => {
                "Smart contracts are not active on this network yet.".into()
            }
            Self::GasLimitTooHigh => format!(
                "The gas limit is too high. One transaction may use {MAX_CALL_GAS} at most."
            ),
            Self::CodeTooLarge => {
                format!("The code of the contract is too large. At most {MAX_INIT_CODE_LEN} bytes.")
            }
            Self::Rejected => "The contract engine has rejected the transaction.".into(),
            Self::Stake(error) => error.explain(),
            Self::Session(error) => error.explain(),
            Self::SponsorCannotPay => {
                "The sponsor has too little KISI for the highest fee, or has never sent a \
                 transaction."
                    .into()
            }
        }
    }
}

impl Explain for SessionError {
    fn explain(&self) -> String {
        match self {
            Self::NotSupported => "Sessions are not active on this network yet.".into(),
            Self::NotOpen => "This session does not exist, or it is over.".into(),
            Self::WrongTime => "A session has to end in the future, after 7 days at most.".into(),
            Self::TooMany => {
                format!("An account can have {MAX_SESSIONS} sessions at most. End one first.")
            }
            Self::TooManyTargets => format!(
                "A session can name {MAX_TARGETS} contracts at most, and as many functions of each."
            ),
            Self::NotAllowed => "The session does not allow this.".into(),
            Self::LimitReached => "This is more than the session may still spend.".into(),
        }
    }
}

impl Explain for StakeError {
    fn explain(&self) -> String {
        match self {
            Self::NotSupported => "Staking is not active on this network yet.".into(),
            Self::UnknownValidator => "There is no validator with this address.".into(),
            Self::AlreadyValidator => "This account is a validator already.".into(),
            Self::KeyReplaced => {
                "An account that has replaced its key cannot be a validator.".into()
            }
            Self::CommissionTooHigh => format!("The commission is {MAX_COMMISSION}% at most."),
            Self::AmountTooSmall => format!("The smallest amount is {MIN_DELEGATION} KISI."),
            Self::TooManyEntries => format!(
                "One account can delegate to {MAX_ENTRIES} validators at most, and wait for \
                 {MAX_ENTRIES} withdrawals at most."
            ),
            Self::Banned => "This validator has cheated and is excluded forever.".into(),
            Self::NotDelegated => "You have not delegated that much to this validator.".into(),
            Self::NothingToWithdraw => "No withdrawal has finished waiting yet.".into(),
            Self::StakeTooLow => "The stake of this validator is not enough yet.".into(),
            Self::AlreadyCheckedIn => {
                "This validator has checked in for this period already.".into()
            }
            Self::ListFull => format!(
                "There are {MAX_CANDIDATES} validators already, and all of them have a larger stake."
            ),
            Self::CommissionRaised => {
                "The commission cannot rise while others have stake at this validator.".into()
            }
            Self::TooOld => "These votes are too old to be punished.".into(),
            Self::InvalidProof => "These votes do not prove that anybody has cheated.".into(),
        }
    }
}

impl Explain for TransactionError {
    fn explain(&self) -> String {
        match self {
            Self::TooLarge => "The transaction is larger than allowed.",
            Self::Malformed => "This is not a transaction.",
            Self::WrongChain => "This transaction was made for another network.",
            Self::TipAboveFee => "The tip is higher than the total fee.",
            Self::CostOverflow => "The total cost is too large.",
            Self::MissingPublicKey => {
                "The first transaction of an account has to include its public key."
            }
            Self::RedundantPublicKey => {
                "The public key of this account is known already and must not be included again."
            }
            Self::WrongPublicKey => "The public key does not belong to the sender.",
            Self::NotSupported => {
                "Batches, sponsors and sessions are not active on this network yet."
            }
            Self::WrongSteps => "A batch has 1 to 16 steps.",
            Self::WrongSponsor => {
                "The signature of the sponsor is missing, or there is one too many."
            }
            Self::NoSession => "This signature belongs to a session, which is not open.",
            Self::Signature(_) => "The signature is wrong.",
        }
        .into()
    }
}

impl Explain for PoolError {
    fn explain(&self) -> String {
        match self {
            Self::AlreadyKnown => "This transaction is waiting already.",
            Self::ReplacementTooCheap => {
                "To replace a waiting transaction, raise the fee and the tip by at least 10%. \
                 While many transactions wait, it also has to pay as much as all that it replaces."
            }
            Self::AlreadyReported => "The same report or check-in is waiting already.",
            Self::TooManyFromSender => "Too many transactions of this account are waiting.",
            Self::Full => "The queue of the node is full. Try again later.",
            Self::TooLong => "The transaction is too long. At most 64 KiB are allowed.",
            Self::TooManyPrivate => "Too many private transactions are waiting. Try again later.",
            Self::FreeIsPublic => "A transaction that pays nothing cannot be private.",
        }
        .into()
    }
}

impl Explain for AddressError {
    fn explain(&self) -> String {
        match self {
            Self::Invalid => "The address is mistyped or incomplete.",
            Self::WrongPrefix => {
                "This address belongs to another blockchain. KISI addresses start with kisi."
            }
        }
        .into()
    }
}

impl Explain for AmountError {
    fn explain(&self) -> String {
        match self {
            Self::NotANumber => "Write the amount as a plain number with a point, such as 1.5.",
            Self::TooPrecise => "At most 18 digits after the point.",
            Self::TooLarge => "The amount is too large.",
        }
        .into()
    }
}
