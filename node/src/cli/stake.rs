use std::path::PathBuf;

use anyhow::{Result, anyhow, bail, ensure};
use clap::Subcommand;
use kisi_chain::{hex_address, parse_address};
use kisi_core::{
    Action, Address, Amount,
    staking::{REGISTRATION_FEE, StakeAction},
};
use kisinode::{Explain, unix_time};
use serde::Deserialize;
use serde_json::{Value, json};

use super::wallet::{self, Api};

#[derive(Subcommand)]
pub enum Command {
    /// Show all validators, or what an address has delegated.
    #[command(alias = "lihat")]
    Show {
        /// Starts with kisi or 0x.
        address: Option<String>,
        #[command(flatten)]
        api: Api,
    },
    /// Register this wallet as a validator. Run a node with the same wallet
    /// afterwards.
    #[command(alias = "daftar")]
    Register {
        wallet: PathBuf,
        /// Own stake in KISI. Registering costs another 10 KISI.
        amount: String,
        /// Share of the rewards that the validator keeps, in percent. Fixed forever.
        #[arg(long, alias = "komisi", default_value_t = 5)]
        commission: u8,
        #[command(flatten)]
        api: Api,
    },
    /// Delegate KISI to one or several validators in equal parts.
    #[command(alias = "titip")]
    Delegate {
        wallet: PathBuf,
        /// Total amount in KISI.
        amount: String,
        /// Addresses of validators. Without any, all active ones get a part.
        validators: Vec<String>,
        #[command(flatten)]
        api: Api,
    },
    /// Take back a delegation. The KISI can be claimed after a waiting time.
    #[command(alias = "tarik")]
    Withdraw {
        wallet: PathBuf,
        /// Address of the validator.
        validator: String,
        /// Amount in KISI. Without it, everything.
        #[arg(long, alias = "jumlah")]
        amount: Option<String>,
        #[command(flatten)]
        api: Api,
    },
    /// Claim everything that has finished waiting.
    #[command(alias = "ambil")]
    Claim {
        wallet: PathBuf,
        #[command(flatten)]
        api: Api,
    },
}

pub fn run(command: Command) -> Result<()> {
    let (wallet, action, api) = match command {
        Command::Show { address, api } => {
            return match address {
                Some(address) => show_own(parse(&address)?, &api),
                None => show_validators(&api),
            };
        }
        Command::Register {
            wallet,
            amount,
            commission,
            api,
        } => {
            let amount = kisi(&amount)?;
            println!("Fee for registering: {REGISTRATION_FEE} KISI");
            (wallet, StakeAction::Register { commission, amount }, api)
        }
        Command::Delegate {
            wallet,
            amount,
            validators,
            api,
        } => {
            let validators = if validators.is_empty() {
                let stakes = validators_now(&api)?;
                let active = stakes.validators.iter().filter(|v| v.votes_percent > 0.0);
                let active = active.map(|v| Ok((parse(&v.name)?, v.commission_percent)));
                let active = active.collect::<Result<Vec<_>>>()?;
                // It could name only those of its owner
                if !wallet::is_local(&api.node) {
                    println!("The node at {} says that these are active:", api.node);
                    for (validator, commission) in &active {
                        println!("{validator} (commission {commission}%)");
                    }
                    bail!("it is not your own node, so name the validators that you want")
                }
                active.into_iter().map(|(name, _)| name).collect()
            } else {
                let all = validators.iter().map(|address| parse(address));
                all.collect::<Result<Vec<_>>>()?
            };
            let targets = spread(kisi(&amount)?, validators)?;
            for (validator, amount) in &targets {
                println!("{amount} KISI to {validator}");
            }
            (wallet, StakeAction::Delegate { targets }, api)
        }
        Command::Withdraw {
            wallet,
            validator,
            amount,
            api,
        } => {
            let action = StakeAction::Undelegate {
                validator: parse(&validator)?,
                amount: amount.as_deref().map(kisi).transpose()?,
            };
            (wallet, action, api)
        }
        Command::Claim { wallet, api } => (wallet, StakeAction::Withdraw, api),
    };
    wallet::execute(&wallet, Action::Stake(action), &api)?;
    Ok(())
}

fn kisi(text: &str) -> Result<Amount> {
    text.parse()
        .map_err(|error: kisi_core::AmountError| anyhow!(error.explain()))
}

fn parse(text: &str) -> Result<Address> {
    parse_address(text).map_err(|error| anyhow!("{text}: {}", error.explain()))
}

/// Equal parts for everybody. What cannot be divided goes to the first one.
fn spread(amount: Amount, mut validators: Vec<Address>) -> Result<Vec<(Address, Amount)>> {
    validators.sort();
    validators.dedup();
    ensure!(!validators.is_empty(), "no validator is active yet");
    let count = validators.len() as u128;
    let (part, rest) = (amount.units() / count, amount.units() % count);
    let parts = validators
        .into_iter()
        .enumerate()
        .map(|(position, address)| {
            let extra = if position == 0 { rest } else { 0 };
            (address, Amount::from_units(part + extra))
        });
    Ok(parts.collect())
}

/// Answers of the node. Numbers are in the hexadecimal format of Ethereum.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stakes {
    next_period: String,
    rewards_from: Option<String>,
    daily_rewards: String,
    min_total_stake: String,
    validators: Vec<StakedValidator>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StakedValidator {
    name: String,
    stake: String,
    commission_percent: u8,
    votes_percent: f64,
    is_present: bool,
}

fn validators_now(api: &Api) -> Result<Stakes> {
    let stakes: Option<Stakes> = api.rpc("kisi_getValidators", json!([]))?;
    match stakes {
        Some(stakes) => Ok(stakes),
        None => bail!("staking has not begun on this network"),
    }
}

fn number(text: &str) -> Result<u128> {
    let digits = text.trim_start_matches("0x");
    u128::from_str_radix(digits, 16).map_err(|_| anyhow!("the answer of the node is damaged"))
}

/// Two decimals are enough to read, and rounding down promises nothing.
fn rounded(text: &str) -> Result<Amount> {
    let cent = Amount::ONE_KISI.units() / 100;
    Ok(Amount::from_units(number(text)? / cent * cent))
}

/// How far a moment lies ahead.
fn until(time: &str) -> Result<String> {
    let left = number(time)?.saturating_sub(unix_time().as_secs().into());
    Ok(match left {
        0 => "in a moment".into(),
        1..3_600 => format!("in {} min", left.div_ceil(60)),
        3_600..172_800 => format!("in {} h", left / 3_600),
        _ => format!("in {} days", left / 86_400),
    })
}

fn show_validators(api: &Api) -> Result<()> {
    let stakes = validators_now(api)?;
    for validator in &stakes.validators {
        let state = match (validator.votes_percent > 0.0, validator.is_present) {
            (true, _) => format!("{:.2}% of the votes", validator.votes_percent),
            (false, true) => "joins in the next period".into(),
            (false, false) => "not active".into(),
        };
        let (name, stake) = (&validator.name, rounded(&validator.stake)?);
        let commission = validator.commission_percent;
        println!("{name}  {stake} KISI  commission {commission}%  {state}");
    }
    println!("\nNext period: {}", until(&stakes.next_period)?);
    if stakes.rewards_from.is_some() {
        let daily = rounded(&stakes.daily_rewards)?;
        println!("Rewards of all validators and delegators: {daily} KISI per day");
    } else {
        let needed = rounded(&stakes.min_total_stake)?;
        println!("Rewards begin when the stake reaches {needed} KISI.");
    }
    Ok(())
}

fn show_own(address: Address, api: &Api) -> Result<()> {
    let own: Value = api.rpc("kisi_getStaker", json!([hex_address(address)]))?;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let entries = |name: &str| own[name].as_array().cloned().unwrap_or_default();
    println!("Delegated: {} KISI", rounded(&text(&own["delegated"]))?);
    for entry in entries("delegations") {
        let validator = parse(&text(&entry["validator"]))?;
        println!(
            "  {} KISI at {validator}",
            rounded(&text(&entry["amount"]))?
        );
    }
    for entry in entries("unbonding") {
        let amount = rounded(&text(&entry["amount"]))?;
        match entry["readyAt"].as_str() {
            Some(time) => println!("Withdrawn: {amount} KISI, can be claimed {}", until(time)?),
            None => println!("Withdrawn: {amount} KISI, can be claimed now"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreads_everything_without_a_rest() {
        let address = |byte| Address::from_bytes([byte; 20]);
        let all = vec![address(3), address(1), address(2), address(1)];
        let parts = spread(Amount::from_units(11), all).unwrap();
        let units: Vec<_> = parts.iter().map(|(to, sum)| (*to, sum.units())).collect();
        assert_eq!(units, [(address(1), 5), (address(2), 3), (address(3), 3)]);
        assert!(spread(Amount::ONE_KISI, vec![]).is_err());
    }
}
