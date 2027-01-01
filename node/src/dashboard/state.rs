//! Everything that the page shows, see `GET /api/state`.

use kisi_chain::Duty;
use kisi_core::{Address, Amount, staking::REGISTRATION_FEE};
use serde::Serialize;

use super::{
    App,
    actions::{self, Last, Refusal},
    lock,
    machine::Machine,
};
use crate::{Node, unix_time};

/// Amounts are in the smallest unit, times are Unix seconds.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    version: &'static str,
    now: u64,
    node: NodeState,
    wallet: Option<Wallet>,
    pub(super) phase: Phase,
    validator: Option<Validator>,
    unbonding: Vec<Unbonding>,
    staking: Staking,
    machine: Option<Machine>,
    pub(super) last: Option<Last>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NodeState {
    height: u64,
    block_time: u64,
    peers: usize,
    syncing: bool,
    outdated: bool,
    slot_seconds: u64,
}

#[derive(Serialize)]
struct Wallet {
    address: String,
    balance: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Validator {
    stake: String,
    own: String,
    commission: u8,
    votes_percent: f64,
}

#[derive(Serialize)]
struct Unbonding {
    amount: String,
    ready: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Staking {
    min_stake: String,
    registration_fee: String,
    active_stake: String,
    daily_rewards: String,
    rewards_from: Option<u64>,
    next_period: u64,
    period_seconds: u64,
    unbonding_seconds: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    None,
    Idle,
    Waits,
    Listening,
    Votes,
    Leaving,
    Stopped,
    SameKey,
    Banned,
}

/// `duty` is `None` if the node does not hold the key anymore.
fn phase(registered: bool, banned: bool, duty: Option<Duty>, listening: bool) -> Phase {
    if banned {
        return Phase::Banned;
    }
    // A server only gives up its key if another machine votes with it
    let Some(duty) = duty else {
        return Phase::SameKey;
    };
    match duty {
        // Appointed validators are elected without being registered
        Duty { elected: true, .. } if listening => Phase::Listening,
        Duty {
            elected: true,
            leaving: true,
            ..
        } => Phase::Leaving,
        Duty { elected: true, .. } => Phase::Votes,
        _ if !registered => Phase::None,
        Duty {
            leaving: true,
            checked_in: true,
            ..
        } => Phase::Leaving,
        Duty { leaving: true, .. } => Phase::Stopped,
        Duty {
            checked_in: true, ..
        } => Phase::Waits,
        _ => Phase::Idle,
    }
}

pub fn read(app: &App) -> Result<Dashboard, Refusal> {
    let shared = &app.0.node;
    let machine = lock(&app.0.machine).sample();
    let me = app.0.account.as_ref().map(|account| account.address());
    let node = shared.lock();
    // Only the node itself knows about its key and the waiting transactions
    let (duty, listening, last) = actions::reading(|| {
        let mut last = lock(&app.0.last);
        actions::follow(&node, &mut last, unix_time().as_secs())?;
        Ok((node.duty()?, node.is_listening(), last.clone()))
    })?;
    let live = Live {
        peers: shared.peers(),
        syncing: shared.is_syncing(),
        outdated: node.is_outdated(),
        duty,
        listening,
    };
    // The rest reads much from the disk, so that happens without the lock
    let reader = actions::reading(|| {
        let store = node.store().reader()?;
        Ok(store.map(|store| node.reader(store)).transpose()?)
    })?;
    let mut state = match reader {
        Some(reader) => {
            drop(node);
            actions::reading(|| Ok(view(&reader, me, &live)?))?
        }
        // A node in memory, as in tests, has to answer with the lock
        None => actions::reading(|| Ok(view(&node, me, &live)?))?,
    };
    state.machine = machine;
    state.last = last;
    Ok(state)
}

/// What a reader of the chain cannot tell.
struct Live {
    peers: usize,
    syncing: bool,
    outdated: bool,
    duty: Option<Duty>,
    listening: bool,
}

fn text(amount: Amount) -> String {
    amount.units().to_string()
}

fn view(node: &Node, me: Option<Address>, live: &Live) -> anyhow::Result<Dashboard> {
    let now = unix_time().as_secs();
    let genesis = node.genesis();
    let tip = node.tip();
    let slot_seconds = genesis.rules.slot_seconds;
    let stakes = node.stakes()?;
    let time = |slot| genesis.slot_time(slot);

    // The rules are known before the first block with stakes
    let rules = node.spec().staking_at(node.next_slot());
    let period = rules.map_or(0, |rules| rules.period_slots * slot_seconds);
    let mut staking = Staking {
        min_stake: text(rules.map_or(Amount::ZERO, |rules| rules.min_stake)),
        registration_fee: text(REGISTRATION_FEE),
        active_stake: "0".into(),
        daily_rewards: "0".into(),
        rewards_from: None,
        next_period: 0,
        period_seconds: period,
        unbonding_seconds: rules.map_or(0, |rules| rules.unbonding_periods * period),
    };
    if let Some(stakes) = &stakes {
        let active = stakes.validators.iter().filter(|v| v.votes > 0);
        staking = Staking {
            min_stake: text(stakes.min_stake),
            active_stake: active.map(|v| v.stake.units()).sum::<u128>().to_string(),
            daily_rewards: text(stakes.daily_rewards),
            rewards_from: stakes.rewards_from.map(time),
            next_period: time(stakes.next_period),
            ..staking
        };
    }

    let (mut wallet, mut validator, mut unbonding) = (None, None, Vec::new());
    let mut current = Phase::None;
    if let Some(me) = me {
        wallet = Some(Wallet {
            address: me.to_string(),
            balance: text(node.account(me)?.balance),
        });
        let own = node.stakes_of(me)?;
        unbonding = own
            .unbonding
            .iter()
            .map(|entry| Unbonding {
                amount: text(entry.amount),
                // A time that has passed means it can be claimed, which it cannot
                // yet if the period has not started
                ready: entry.ready.map_or(now, |slot| time(slot).max(now + 1)),
            })
            .collect();
        let known = node.ledger().validator(me)?;
        let listed = stakes
            .iter()
            .flat_map(|stakes| &stakes.validators)
            .find(|v| v.address == me);
        let banned = known.as_ref().is_some_and(|known| known.banned);
        if let Some(known) = known.filter(|_| listed.is_some() || banned) {
            let mine = own.delegations.iter().find(|(to, _)| *to == me);
            validator = Some(Validator {
                stake: text(node.ledger().stake_of(me)?),
                own: text(mine.map_or(Amount::ZERO, |(_, amount)| *amount)),
                commission: known.commission,
                votes_percent: listed.map_or(0.0, |v| f64::from(v.votes) / 100.0),
            });
        }
        current = phase(listed.is_some(), banned, live.duty, live.listening);
    }

    Ok(Dashboard {
        version: env!("CARGO_PKG_VERSION"),
        now,
        node: NodeState {
            height: tip.height,
            block_time: time(tip.slot),
            peers: live.peers,
            syncing: live.syncing,
            outdated: live.outdated,
            slot_seconds,
        },
        wallet,
        phase: current,
        validator,
        unbonding,
        staking,
        machine: None,
        last: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_phase_follows_from_what_the_node_does() {
        let duty = |elected, checked_in, leaving| {
            Some(Duty {
                elected,
                votes: elected,
                checked_in,
                elsewhere: false,
                leaving,
            })
        };
        let cases = [
            (false, false, duty(false, false, false), false, Phase::None),
            (false, false, duty(false, false, true), false, Phase::None),
            (false, false, duty(true, false, false), false, Phase::Votes),
            (true, false, duty(false, false, false), false, Phase::Idle),
            (true, false, duty(false, true, false), false, Phase::Waits),
            (true, false, duty(true, true, false), true, Phase::Listening),
            (true, false, duty(true, true, true), true, Phase::Listening),
            (true, false, duty(true, true, false), false, Phase::Votes),
            (true, false, duty(true, false, true), false, Phase::Leaving),
            (true, false, duty(false, true, true), false, Phase::Leaving),
            (true, false, duty(false, false, true), false, Phase::Stopped),
            (true, false, None, false, Phase::SameKey),
            (true, true, duty(true, true, false), false, Phase::Banned),
            (true, true, None, false, Phase::Banned),
        ];
        for (registered, banned, duty, listening, expected) in cases {
            let got = phase(registered, banned, duty, listening);
            assert_eq!(got, expected, "{registered} {banned} {duty:?} {listening}");
        }
    }
}
