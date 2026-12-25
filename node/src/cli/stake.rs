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
    /// Menampilkan semua validator, atau titipan sebuah alamat.
    Lihat {
        /// Berawalan kisi1 atau 0x.
        address: Option<String>,
        #[command(flatten)]
        api: Api,
    },
    /// Mendaftarkan wallet ini sebagai validator. Setelah itu, jalankan node dengan
    /// wallet yang sama.
    Daftar {
        wallet: PathBuf,
        /// Stake sendiri dalam KISI. Pendaftarannya memakan 10 KISI lagi.
        amount: String,
        /// Bagian reward yang disimpan validator, dalam persen. Tidak bisa diubah.
        #[arg(long, default_value_t = 5)]
        komisi: u8,
        #[command(flatten)]
        api: Api,
    },
    /// Menitipkan KISI ke satu atau beberapa validator, sama besar.
    Titip {
        wallet: PathBuf,
        /// Jumlah seluruhnya dalam KISI.
        amount: String,
        /// Alamat validator. Tanpa ini, dibagi ke semua yang sedang aktif.
        validators: Vec<String>,
        #[command(flatten)]
        api: Api,
    },
    /// Menarik titipan. KISI-nya bisa diambil setelah masa tunggu.
    Tarik {
        wallet: PathBuf,
        /// Alamat validator.
        validator: String,
        /// Jumlah dalam KISI. Tanpa ini, semuanya.
        #[arg(long)]
        jumlah: Option<String>,
        #[command(flatten)]
        api: Api,
    },
    /// Mengambil semua penarikan yang sudah selesai menunggu.
    Ambil {
        wallet: PathBuf,
        #[command(flatten)]
        api: Api,
    },
}

pub fn run(command: Command) -> Result<()> {
    let (wallet, action, api) = match command {
        Command::Lihat { address, api } => {
            return match address {
                Some(address) => show_own(parse(&address)?, &api),
                None => show_validators(&api),
            };
        }
        Command::Daftar {
            wallet,
            amount,
            komisi,
            api,
        } => {
            let amount = kisi(&amount)?;
            println!("Biaya pendaftaran: {REGISTRATION_FEE} KISI");
            let commission = komisi;
            (wallet, StakeAction::Register { commission, amount }, api)
        }
        Command::Titip {
            wallet,
            amount,
            validators,
            api,
        } => {
            let validators = if validators.is_empty() {
                let stakes = validators_now(&api)?;
                let active = stakes.validators.iter().filter(|v| v.votes_percent > 0.0);
                active.map(|v| parse(&v.name)).collect::<Result<_>>()?
            } else {
                let all = validators.iter().map(|address| parse(address));
                all.collect::<Result<Vec<_>>>()?
            };
            let targets = spread(kisi(&amount)?, validators)?;
            for (validator, amount) in &targets {
                println!("{amount} KISI ke {validator}");
            }
            (wallet, StakeAction::Delegate { targets }, api)
        }
        Command::Tarik {
            wallet,
            validator,
            jumlah,
            api,
        } => {
            let action = StakeAction::Undelegate {
                validator: parse(&validator)?,
                amount: jumlah.as_deref().map(kisi).transpose()?,
            };
            (wallet, action, api)
        }
        Command::Ambil { wallet, api } => (wallet, StakeAction::Withdraw, api),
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
    ensure!(!validators.is_empty(), "belum ada validator yang aktif");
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
        None => bail!("staking belum dimulai di jaringan ini"),
    }
}

fn number(text: &str) -> Result<u128> {
    let digits = text.trim_start_matches("0x");
    u128::from_str_radix(digits, 16).map_err(|_| anyhow!("jawaban node rusak"))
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
        0 => "sebentar lagi".into(),
        1..3_600 => format!("{} menit lagi", left.div_ceil(60)),
        3_600..172_800 => format!("{} jam lagi", left / 3_600),
        _ => format!("{} hari lagi", left / 86_400),
    })
}

fn show_validators(api: &Api) -> Result<()> {
    let stakes = validators_now(api)?;
    for validator in &stakes.validators {
        let state = match (validator.votes_percent > 0.0, validator.is_present) {
            (true, _) => format!("{:.2}% suara", validator.votes_percent),
            (false, true) => "masuk di masa berikutnya".into(),
            (false, false) => "tidak aktif".into(),
        };
        let (name, stake) = (&validator.name, rounded(&validator.stake)?);
        let commission = validator.commission_percent;
        println!("{name}  {stake} KISI  komisi {commission}%  {state}");
    }
    println!("\nMasa berikutnya: {}", until(&stakes.next_period)?);
    if stakes.rewards_from.is_some() {
        let daily = rounded(&stakes.daily_rewards)?;
        println!("Reward semua validator dan penitip: {daily} KISI per hari");
    } else {
        let needed = rounded(&stakes.min_total_stake)?;
        println!("Reward dimulai setelah stake mencapai {needed} KISI.");
    }
    Ok(())
}

fn show_own(address: Address, api: &Api) -> Result<()> {
    let own: Value = api.rpc("kisi_getStaker", json!([hex_address(address)]))?;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let entries = |name: &str| own[name].as_array().cloned().unwrap_or_default();
    println!("Dititipkan: {} KISI", rounded(&text(&own["delegated"]))?);
    for entry in entries("delegations") {
        let validator = parse(&text(&entry["validator"]))?;
        println!(
            "  {} KISI di {validator}",
            rounded(&text(&entry["amount"]))?
        );
    }
    for entry in entries("unbonding") {
        let amount = rounded(&text(&entry["amount"]))?;
        match entry["readyAt"].as_str() {
            Some(time) => println!("Ditarik: {amount} KISI, bisa diambil {}", until(time)?),
            None => println!("Ditarik: {amount} KISI, sudah bisa diambil"),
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
