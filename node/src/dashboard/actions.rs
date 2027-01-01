//! What the operator can do: manage the own stake, and stop or start the validator.
//! Nothing here sends KISI anywhere else.

use std::panic::{AssertUnwindSafe, catch_unwind};

use kisi_chain::{Fee, Position, Storage, SubmitError, Witness, hex, sign, suggested_fee, unhex};
use kisi_core::{
    Action as ChainAction, Address, Amount, Transaction,
    crypto::{Hash, tagged_hash},
    ledger::{ApplyError, check_stake},
    staking::StakeAction,
    wallet::Account,
};
use serde::{Deserialize, Serialize};

use super::{App, auth, lock};
use crate::{Explain, Node, random, unix_time};

/// After this, a transaction that still waits no longer blocks other actions.
const GIVE_UP: u64 = 10 * 60;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Action {
    Register { amount: String, commission: u8 },
    Add { amount: String },
    Withdraw { amount: Option<String> },
    Claim,
    Stop,
    Start,
}

pub enum Refusal {
    /// The reason, for the operator.
    Message(String),
    /// Another transaction still waits.
    Busy,
    /// The action needs a proof that it is meant, and had none or a wrong one.
    Confirm,
    /// Too many wrong codes or passkeys.
    TooMany,
    /// The fee has risen above the one that the operator has seen.
    Dearer,
    Internal,
}

/// Storage errors. The cause goes to the log of the node, not to the browser.
impl From<anyhow::Error> for Refusal {
    fn from(error: anyhow::Error) -> Self {
        eprintln!("dashboard: {error:?}");
        Self::Internal
    }
}

/// Names exactly this action, so that a confirmation of one is none of another.
pub fn hash_of(action: &Action) -> Hash {
    let json = serde_json::to_vec(action).expect("an action is plain data");
    tagged_hash("KISI-v1/dashboard-action", &[&json])
}

fn refuse(message: &str) -> Refusal {
    Refusal::Message(message.into())
}

impl From<ApplyError> for Refusal {
    fn from(error: ApplyError) -> Self {
        match error {
            ApplyError::Invalid(error) => Self::Message(error.explain()),
            ApplyError::BlockFull => Self::Message(SubmitError::TooLargeForBlock.explain()),
            ApplyError::Storage(error) => error.into(),
        }
    }
}

/// The newest transaction of the dashboard.
#[derive(Clone, Serialize)]
pub struct Last {
    pub kind: &'static str,
    pub state: Progress,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Progress {
    Waiting,
    Done,
    Failed,
}

/// Looks whether the waiting transaction is in a block by now.
pub fn follow(node: &Node, last: &mut Option<Last>, now: u64) -> anyhow::Result<()> {
    let Some(last) = last.as_mut().filter(|l| l.state == Progress::Waiting) else {
        return Ok(());
    };
    let id: Option<Hash> = unhex(&last.id);
    let Some(id) = id else {
        return Ok(());
    };
    let fail = |last: &mut Last, message: &str| {
        (last.state, last.message) = (Progress::Failed, Some(message.into()));
    };
    if let Some(included) = node.store().transaction(&id)? {
        let block = node.store().block(included.height)?;
        let outcomes = block.map(|block| node.outcomes(&block)).transpose()?;
        let outcome = outcomes.and_then(|all| all.into_iter().nth(included.position as usize));
        last.height = Some(included.height);
        if outcome.is_none_or(|outcome| outcome.receipt.success) {
            last.state = Progress::Done;
        } else {
            fail(last, "The transaction failed, and only the fee was paid.");
        }
    } else if node.waiting_transaction(&id).is_none() {
        fail(last, "The node has dropped the transaction.");
    } else if now.saturating_sub(last.time) >= GIVE_UP {
        fail(last, "Still not in a block. It may arrive later.");
    }
    Ok(())
}

/// Amounts come in the smallest unit, as digits.
pub(super) fn units(text: &str) -> Result<Amount, Refusal> {
    let is_number = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let number = is_number.then(|| text.parse().ok()).flatten();
    number
        .map(Amount::from_units)
        .ok_or_else(|| refuse("The amount is not a number."))
}

/// What goes to the chain, or `None` for an action that only concerns this node.
fn stake_action(action: &Action, me: Address) -> Result<Option<StakeAction>, Refusal> {
    Ok(Some(match action {
        Action::Register { amount, commission } => StakeAction::Register {
            commission: *commission,
            amount: units(amount)?,
        },
        Action::Add { amount } => StakeAction::Delegate {
            targets: vec![(me, units(amount)?)],
        },
        Action::Withdraw { amount } => StakeAction::Undelegate {
            validator: me,
            amount: amount.as_deref().map(units).transpose()?,
        },
        Action::Claim => StakeAction::Withdraw,
        Action::Stop | Action::Start => return Ok(None),
    }))
}

fn kind(action: &Action) -> &'static str {
    match action {
        Action::Register { .. } => "register",
        Action::Add { .. } => "add",
        Action::Withdraw { .. } => "withdraw",
        Action::Claim => "claim",
        Action::Stop => "stop",
        Action::Start => "start",
    }
}

struct Prepared {
    position: Position,
    action: ChainAction,
    gas: u64,
    fee: Fee,
}

impl Prepared {
    fn highest_fee(&self) -> Result<Amount, Refusal> {
        let fee = self.fee.max.checked_mul(self.gas);
        fee.ok_or_else(|| refuse("The fee is too high."))
    }

    fn sign(self, account: &Account) -> Transaction {
        let Self {
            position,
            action,
            gas,
            fee,
        } = self;
        sign(account, position, action, gas, fee, &random())
    }
}

/// Everything that a transaction needs before it is signed, if it can succeed.
fn prepare(node: &Node, account: &Account, stake: StakeAction) -> Result<Prepared, Refusal> {
    let sender = account.address();
    let pending = node.pending(sender)?;
    let first = pending.key.is_none();
    let key = pending.key.unwrap_or_else(|| account.public_key());
    let (spec, slot) = (node.spec(), node.next_slot());
    let from = (sender, Some(&key));
    check_stake(spec, node.tip(), node.store(), slot, from, &stake)?;
    let value = stake.value();
    let action = ChainAction::Stake(stake);
    let gas = node.gas_limit_for(sender, &action, Witness::of_account(first));
    let gas = match gas {
        Ok(Ok(gas)) => gas,
        Ok(Err(_)) => return Err(refuse("This transaction would fail.")),
        Err(error) => return Err(anyhow::anyhow!("{error:?}").into()),
    };
    let fee = suggested_fee(node.base_fee()).ok_or_else(|| refuse("The fee is too high."))?;
    let prepared = Prepared {
        position: Position {
            chain_id: node.genesis().chain_id,
            nonce: pending.next_nonce,
            first,
        },
        action,
        gas,
        fee,
    };
    let needed = prepared
        .highest_fee()?
        .checked_add(value)
        .and_then(|sum| sum.checked_add(pending.reserved));
    let balance = node.account(sender)?.balance;
    if needed.is_none_or(|needed| needed > balance) {
        return Err(refuse(
            "The balance does not cover the amount and the highest fee.",
        ));
    }
    Ok(prepared)
}

/// Reads with the lock of the node. A panic is caught while the lock is still held, so
/// that it does not stop the node, see `SharedNode::lock`. Only for work that changes
/// nothing.
pub(super) fn reading<T>(work: impl FnOnce() -> Result<T, Refusal>) -> Result<T, Refusal> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(Refusal::Internal))
}

fn account(app: &App) -> Result<&Account, Refusal> {
    let account = app.0.account.as_ref();
    account.ok_or_else(|| refuse("This node runs without a wallet."))
}

/// The highest fee of an action.
pub fn quote(app: &App, action: Action) -> Result<Amount, Refusal> {
    let account = account(app)?;
    let Some(stake) = stake_action(&action, account.address())? else {
        return Ok(Amount::ZERO);
    };
    let node = app.0.node.lock();
    reading(|| prepare(&node, account, stake)?.highest_fee())
}

/// Signs no higher fee than `shown`.
pub fn act(app: &App, action: Action, shown: Amount) -> Result<(), Refusal> {
    let account = account(app)?;
    let stake = stake_action(&action, account.address())?;
    // Kept to the end, so that two requests cannot both find nothing waiting
    let mut node = app.0.node.lock();
    let prepared = reading(|| {
        let mut last = lock(&app.0.last);
        follow(&node, &mut last, unix_time().as_secs())?;
        if last.as_ref().is_some_and(|l| l.state == Progress::Waiting) {
            return Err(Refusal::Busy);
        }
        let prepared = stake.map(|stake| prepare(&node, account, stake));
        let prepared = prepared.transpose()?;
        if let Some(prepared) = &prepared
            && prepared.highest_fee()? > shown
        {
            return Err(Refusal::Dearer);
        }
        Ok(prepared.map(|p| p.sign(account)))
    })?;
    let Some(tx) = prepared else {
        let stop = matches!(action, Action::Stop);
        // Stored first: a wish that a restart forgets is worse than none
        auth::set_stop_wish(&app.0.dir, stop)?;
        if stop {
            node.leave();
        } else {
            node.stay();
        }
        return Ok(());
    };
    // Changes the node, so a panic here is not caught, as with RPC
    let id = node.submit(tx).map_err(|error| match error {
        SubmitError::Storage(error) => Refusal::from(error),
        error => Refusal::Message(error.explain()),
    })?;
    app.0.node.announce(&node);
    *lock(&app.0.last) = Some(Last {
        kind: kind(&action),
        state: Progress::Waiting,
        id: hex(&id),
        height: None,
        message: None,
        time: unix_time().as_secs(),
    });
    Ok(())
}
