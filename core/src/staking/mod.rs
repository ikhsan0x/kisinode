//! Stake, rewards and penalties. The rules are explained in docs/STAKING.md.
//!
//! Time is counted in periods of about an hour. The first block of each period pays
//! the rewards of the one before, and elects the validators for all later blocks.

mod book;
mod emission;
mod waiting;

use borsh::{BorshDeserialize, BorshSerialize};

pub(crate) use book::{Book, Payout, Request};
pub use emission::emitted_after;
pub use waiting::Newcomer;
pub(crate) use waiting::{Settled, Waiting, join};

use crate::{
    Address, Amount, ValidatorSet,
    consensus::{Ballot, Vote, VoteKind},
    crypto::{Hash, PublicKey, Signature},
    evm::U256,
};

/// Becoming a validator costs this much, since the network remembers every
/// validator forever.
pub const REGISTRATION_FEE: Amount = Amount::from_units(10 * Amount::ONE_KISI.units());
/// Anything smaller would not be worth the space it takes.
pub const MIN_DELEGATION: Amount = Amount::ONE_KISI;
/// Highest share of the rewards that a validator can keep, in percent.
pub const MAX_COMMISSION: u8 = 50;
/// Validators that one account can delegate to, and withdrawals that it can wait for.
pub const MAX_ENTRIES: usize = 16;
/// Validators that take part in elections. Whoever has the least stake makes room.
pub const MAX_CANDIDATES: usize = 128;
/// Share of the rewards for the community pool, in percent.
pub const COMMUNITY_PERCENT: u8 = 30;
/// What a validator and everybody who trusted it lose for two contradicting votes,
/// in percent.
pub const PENALTY_PERCENT: u8 = 5;
/// Share of the penalty for whoever reported it, in percent.
pub const REPORTER_PERCENT: u8 = 10;
/// An absent validator with less than one part in this many of the stake that its votes
/// stand for counts as leaving.
pub const LEAVING_PART: u64 = 2;

/// Limits that may differ between networks, or change with an upgrade.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize)]
pub struct StakingRules {
    /// Length of a period.
    pub period_slots: u64,
    /// More of them make the network safer, but every block needs more traffic.
    pub max_validators: u16,
    /// Stake that a validator needs, delegations included.
    pub min_stake: Amount,
    /// Periods until undelegated money can be withdrawn. Can be taken away until
    /// then, so nobody can cheat and be gone.
    pub unbonding_periods: u64,
    /// Below this much stake in total, the previous validators remain.
    pub min_total_stake: Amount,
    /// Validators needed for the first election.
    pub min_validators: u16,
    /// Gets money from the community pool in every period, up to a balance. Meant
    /// for small gifts to new users.
    pub faucet: Option<(Address, Amount)>,
}

impl StakingRules {
    pub(crate) fn is_valid(&self) -> bool {
        self.period_slots >= 2
            && (1..=ValidatorSet::MAX_LEN).contains(&usize::from(self.max_validators))
            && self.min_stake >= Amount::ONE_KISI
            && self.unbonding_periods > 0
            && (1..=self.max_validators).contains(&self.min_validators)
    }
}

/// What an account can do about stakes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum StakeAction {
    /// Makes the sender a validator that signs with the key of its account.
    Register {
        /// Share of the rewards that the validator keeps, in percent.
        commission: u8,
        /// Its own stake.
        amount: Amount,
    } = 0,
    /// Adds stake to validators, sorted by address.
    Delegate { targets: Vec<(Address, Amount)> } = 1,
    /// Takes stake back, or all of it without an `amount`. Takes everything too if
    /// less than [`MIN_DELEGATION`] would be left.
    Undelegate {
        validator: Address,
        amount: Option<Amount>,
    } = 2,
    /// Pays out everything that has waited long enough.
    Withdraw = 3,
    /// Tells that this validator is still there. Needed once in every period.
    CheckIn = 4,
    /// Proves that a validator cheated.
    Report(Box<DoubleVote>) = 5,
    /// The same as [`Self::CheckIn`], and shows the last link of its secrets, see
    /// [`crate::randomness`]. Exists from a certain upgrade on.
    CheckInWithLink {
        /// The period that the secrets belong to. If the block comes in another one, only
        /// the check-in counts.
        period: u64,
        link: Hash,
    } = 6,
}

impl StakeAction {
    /// What the sender pays for this, apart from fees.
    pub fn value(&self) -> Amount {
        let sum = |amounts: &mut dyn Iterator<Item = Amount>| {
            // No account can hold more than u128::MAX, so nobody can afford that
            let units = amounts.map(Amount::units);
            Amount::from_units(units.fold(0, u128::saturating_add))
        };
        match self {
            Self::Register { amount, .. } => sum(&mut [*amount, REGISTRATION_FEE].into_iter()),
            Self::Delegate { targets } => sum(&mut targets.iter().map(|(_, amount)| *amount)),
            Self::Undelegate { .. }
            | Self::Withdraw
            | Self::CheckIn
            | Self::CheckInWithLink { .. }
            | Self::Report(_) => Amount::ZERO,
        }
    }

    /// Whether this costs no fee. Validators may have no balance at all, and the
    /// network needs them to do this. Nobody can do it often.
    pub fn is_free(&self) -> bool {
        self.is_check_in() || matches!(self, Self::Report(_))
    }

    pub fn is_check_in(&self) -> bool {
        matches!(self, Self::CheckIn | Self::CheckInWithLink { .. })
    }

    /// Whether this only exists from the upgrade with random numbers on.
    pub fn is_extended(&self) -> bool {
        matches!(self, Self::CheckInWithLink { .. })
    }
}

/// Two votes of one validator that contradict each other. Honest programs never do
/// this, not even after a crash.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct DoubleVote {
    pub validator: Address,
    pub kind: VoteKind,
    pub height: u64,
    pub slot: u64,
    /// Two blocks, sorted by id, with a signature for each.
    pub votes: [(Hash, Signature); 2],
}

impl DoubleVote {
    /// `None` if the votes do not contradict each other.
    pub fn new(validator: Address, first: &Vote, second: &Vote) -> Option<Self> {
        let about = |vote: &Vote| (vote.kind, vote.ballot.height, vote.ballot.slot);
        if about(first) != about(second) || first.ballot.block == second.ballot.block {
            return None;
        }
        let mut votes = [first, second].map(|vote| (vote.ballot.block, vote.signature.clone()));
        votes.sort_by_key(|(block, _)| *block);
        let (kind, height, slot) = about(first);
        Some(Self {
            validator,
            kind,
            height,
            slot,
            votes,
        })
    }

    /// Whether the owner of `key` signed both.
    fn is_proven(&self, network: &Hash, key: &PublicKey) -> bool {
        self.votes[0].0 < self.votes[1].0
            && self.votes.iter().all(|(block, signature)| {
                let ballot = Ballot {
                    height: self.height,
                    slot: self.slot,
                    block: *block,
                };
                ballot.is_signed_by(self.kind, network, key, signature)
            })
    }
}

/// Why nothing can be done about a stake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StakeError {
    #[error("staking is not supported yet")]
    NotSupported,
    #[error("there is no such validator")]
    UnknownValidator,
    #[error("this account is a validator already")]
    AlreadyValidator,
    #[error("an account that has replaced its key cannot become a validator")]
    KeyReplaced,
    #[error("a validator can keep at most {MAX_COMMISSION}% of the rewards")]
    CommissionTooHigh,
    #[error("the smallest possible stake is {MIN_DELEGATION} KISI")]
    AmountTooSmall,
    #[error("only {MAX_ENTRIES} validators and withdrawals per account, in the right order")]
    TooManyEntries,
    #[error("this validator has cheated and is banned forever")]
    Banned,
    #[error("this account has less stake there")]
    NotDelegated,
    #[error("nothing can be withdrawn yet")]
    NothingToWithdraw,
    #[error("the stake of this validator is too low")]
    StakeTooLow,
    #[error("this validator has already checked in")]
    AlreadyCheckedIn,
    #[error("there are {MAX_CANDIDATES} validators already, and all have more stake")]
    ListFull,
    #[error("the votes are too old to be punished")]
    TooOld,
    #[error("the votes do not prove anything")]
    InvalidProof,
    #[error("the commission cannot rise while others have stake there")]
    CommissionRaised,
}

/// The state of the whole system.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Overview {
    /// Number of the current period. The first one is 1.
    pub period: u64,
    /// Slot of the block that started it.
    pub started: u64,
    /// Slot of the first election. Rewards begin there.
    pub rewards_from: Option<u64>,
    /// Everything that was paid as a reward so far.
    pub emitted: Amount,
    /// Everybody who takes part in elections, sorted.
    pub candidates: Vec<Address>,
}

/// Belongs to an address forever.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Validator {
    /// Signs the votes, even if the account gets another key later.
    pub key: PublicKey,
    pub commission: u8,
    pub banned: bool,
    /// The last period in which it was there.
    pub checked_in: u64,
    pub stake: Pot,
}

/// Money of several people. Everybody owns a number of shares, whose value rises
/// with rewards and falls with penalties. So neither needs to touch the owners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Pot {
    pub money: Amount,
    pub shares: u128,
}

impl Pot {
    /// What some of the shares are worth, rounded down.
    pub fn value_of(&self, shares: u128) -> Amount {
        Amount::from_units(mul_div(shares, self.money.units(), self.shares))
    }

    /// Returns the shares for this money.
    fn add(&mut self, money: Amount) -> Option<u128> {
        let shares = match self.shares {
            0 => money.units(),
            _ => mul_div(money.units(), self.shares, self.money.units()),
        };
        self.money = self.money.checked_add(money)?;
        self.shares = self.shares.checked_add(shares)?;
        Some(shares)
    }

    /// Returns the money for these shares. The last ones get everything.
    fn remove(&mut self, shares: u128) -> Option<Amount> {
        let money = self.value_of(shares);
        self.money = self.money.checked_sub(money)?;
        self.shares = self.shares.checked_sub(shares)?;
        Some(money)
    }

    /// The fewest shares that are worth this much.
    fn shares_for(&self, money: Amount) -> u128 {
        if self.money == Amount::ZERO {
            return 0;
        }
        let (money, all) = (U256::from(money.units()), U256::from(self.money.units()));
        let shares = (money * U256::from(self.shares)).div_ceil(all);
        shares.try_into().unwrap_or(u128::MAX)
    }
}

/// Everything that one account has staked.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Staker {
    /// Validators and shares of their stake.
    pub delegations: Vec<(Address, u128)>,
    pub unbonding: Vec<Unbonding>,
}

/// Stake on its way back to its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Unbonding {
    pub validator: Address,
    /// When it was taken back.
    pub period: u64,
    /// Of everything that was taken back from this validator in the same period.
    pub shares: u128,
}

/// `a * b / c`, rounded down. Zero if `c` is, and at most the largest `u128`.
fn mul_div(a: u128, b: u128, c: u128) -> u128 {
    let product = U256::from(a) * U256::from(b);
    let result = product.checked_div(U256::from(c)).unwrap_or_default();
    result.try_into().unwrap_or(u128::MAX)
}

/// `percent` hundredths of an amount, rounded down.
fn percent_of(percent: u8, amount: Amount) -> Amount {
    Amount::from_units(mul_div(amount.units(), percent.into(), 100))
}
