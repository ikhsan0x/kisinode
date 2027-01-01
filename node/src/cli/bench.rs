//! Measures a running network with real transactions.
//!
//! Every round sends coins from one address to many new ones and back again. The
//! new addresses come from the words of the same wallet, in order. So the coins
//! are never lost: whatever an interrupted run leaves behind, the next one finds
//! and returns.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, ensure};
use kisi_chain::{Fee, Position, transfer, transfer_gas};
use kisi_core::{
    Address, Amount, Rules,
    evm::NEW_ACCOUNT_GAS,
    is_extended,
    wallet::{Account, SeedPhrase},
};
use kisinode::{
    Explain,
    api::{AccountInfo, BlockInfo, Status},
    random,
};

use super::wallet::{self, Api};

/// Far away from the numbers that a wallet with several accounts would use.
const FIRST_ACCOUNT: u32 = 1_000_000;
/// Transactions of one account that may wait at once. Nodes accept 64.
const MAX_PER_SENDER: usize = 60;
/// Transactions of all accounts that may wait at once. Nodes accept 5 MB.
const MAX_WAITING: usize = 1_000;
/// Transactions to send before looking for new blocks.
const BURST: usize = 25;
const POLL: Duration = Duration::from_millis(200);
/// Slots without any progress after which something must be wrong.
const PATIENCE: u32 = 20;
const NO_BLOCKS: &str = "the transactions do not get into any block. Make sure that this node is \
                         connected, then take the coins back with --collect";

#[derive(clap::Args)]
pub struct Options {
    /// Wallet that pays. Do not send from it during the test.
    #[arg(long)]
    wallet: PathBuf,
    /// Number of new addresses.
    #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u32).range(1..=1000))]
    accounts: u32,
    /// KISI for every address. Almost all of it comes back.
    #[arg(long, default_value = "1")]
    amount: String,
    /// How many times to send there and back.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=1000))]
    rounds: u32,
    /// Only take back the coins that an interrupted test has left behind.
    #[arg(long)]
    collect: bool,
    #[command(flatten)]
    api: Api,
}

/// An account that takes part, and its next transaction.
struct Sender {
    account: Account,
    nonce: u64,
    /// Whether the ledger still lacks its public key.
    first: bool,
}

/// What one direction of one round has achieved.
struct Phase {
    name: &'static str,
    transactions: usize,
    fees: Amount,
    highest_base_fee: Amount,
    /// From sending until the block arrived, sorted.
    delays: Vec<Duration>,
    /// Slots and transactions of the blocks. Counts only ours.
    blocks: Vec<(u64, usize)>,
}

struct Bench<'a> {
    api: &'a Api,
    status: Status,
    /// Height up to which blocks were read.
    height: u64,
    signing: Duration,
    submitting: Duration,
}

pub fn run(options: &Options) -> Result<()> {
    let api = &options.api;
    let amount: Amount = options
        .amount
        .parse()
        .map_err(|error: kisi_core::AmountError| anyhow!(error.explain()))?;
    let phrase = wallet::open_phrase(&options.wallet)?;
    let status: Status = api.get("/status")?;
    ensure!(
        !status.syncing,
        "this node is still catching up. Try again when it is done"
    );
    api.check_chain(status.chain_id)?;
    let mut bench = Bench {
        api,
        height: status.height,
        status,
        signing: Duration::ZERO,
        submitting: Duration::ZERO,
    };

    let mut source = [bench.sender(Account::new(&phrase, 0, 0))?];
    let home = source[0].account.address();
    let before = bench.balance(home)?;
    println!("Address: {home}");
    println!("Balance: {before} KISI");

    let (next, mut left) = bench.used_accounts(&phrase)?;
    if !left.is_empty() {
        println!("Taking back the coins of {} addresses...", left.len());
        bench.send_back(&mut left, home)?;
    }
    if options.collect {
        println!("Balance now: {} KISI", bench.balance(home)?);
        return Ok(());
    }

    let total = amount.checked_mul(options.accounts.into());
    ensure!(
        total.is_some_and(|total| total < before),
        "the balance does not cover {} addresses x {amount} KISI",
        options.accounts
    );
    println!(
        "\n{} new addresses x {amount} KISI, {} times there and back: {} transactions",
        options.accounts,
        options.rounds,
        2 * options.accounts * options.rounds
    );
    println!("You can stop with Ctrl+C at any time. Take the rest back with --collect.\n");

    let accounts = (next..).take(options.accounts as usize);
    let accounts = accounts.map(|index| bench.sender(Account::new(&phrase, index, 0)));
    let mut accounts = accounts.collect::<Result<Vec<_>>>()?;
    let mut phases = Vec::new();
    for round in 1..=options.rounds {
        if options.rounds > 1 {
            println!("Round {round} of {}", options.rounds);
        }
        phases.push(bench.send_out(&mut source, &accounts, amount)?);
        phases.push(bench.send_back(&mut accounts, home)?);
    }
    bench.summary(&phases);
    let left = accounts.iter().map(|a| bench.balance(a.account.address()));
    let left = left.collect::<Result<Vec<_>>>()?;
    println!("\nBalance now: {} KISI", bench.balance(home)?);
    println!(
        "Left behind: {} KISI at the test addresses, kept for fees and not needed",
        sum(left)
    );
    println!("Take it back with --collect in a few minutes, when fees are lower.");
    Ok(())
}

impl Bench<'_> {
    fn info(&self, address: Address) -> Result<AccountInfo> {
        self.api.get(&format!("/accounts/{address}"))
    }

    fn balance(&self, address: Address) -> Result<Amount> {
        Ok(self.info(address)?.balance.parse()?)
    }

    fn base_fee(&self) -> Result<Amount> {
        Ok(self.api.get::<Status>("/status")?.base_fee.parse()?)
    }

    fn patience(&self) -> Duration {
        Duration::from_secs(self.status.slot_seconds) * PATIENCE
    }

    fn rules(&self) -> Rules {
        Rules {
            slot_seconds: self.status.slot_seconds,
            max_block_len: self.status.max_block_len,
            gas_limit: self.status.gas_limit,
            gas_per_byte: self.status.gas_per_byte,
            ..Rules::default()
        }
    }

    /// Waits for transactions from an earlier run, if there are any.
    fn sender(&self, account: Account) -> Result<Sender> {
        let started = Instant::now();
        let mut info = self.info(account.address())?;
        while info.next_nonce != info.nonce {
            ensure!(started.elapsed() < self.patience(), NO_BLOCKS);
            std::thread::sleep(POLL);
            info = self.info(account.address())?;
        }
        Ok(Sender {
            account,
            nonce: info.nonce,
            first: info.needs_public_key,
        })
    }

    /// Number of the first account that was never used, and the used ones whose
    /// coins are worth the fee for sending them back.
    fn used_accounts(&self, phrase: &SeedPhrase) -> Result<(u32, Vec<Sender>)> {
        let gas = transfer_gas(&self.rules(), true);
        let fee = self.base_fee()?.units() * u128::from(gas);
        let worth = (fee * 10).max(Amount::ONE_KISI.units() / 100);
        let mut left = Vec::new();
        // Coins go out in order, so there are no gaps
        for index in FIRST_ACCOUNT.. {
            // First, because the balance may change while this waits
            let sender = self.sender(Account::new(phrase, index, 0))?;
            let balance = self.balance(sender.account.address())?;
            if sender.nonce == 0 && balance == Amount::ZERO {
                return Ok((index, left));
            }
            if balance.units() >= worth {
                left.push(sender);
            }
        }
        Err(anyhow!("all test addresses are used up"))
    }

    fn send_out(
        &mut self,
        source: &mut [Sender],
        accounts: &[Sender],
        amount: Amount,
    ) -> Result<Phase> {
        let fee = self.fee(accounts.len(), false, None)?;
        let jobs = accounts
            .iter()
            .map(|receiver| (0, receiver.account.address(), amount));
        // Somebody has to pay for keeping them
        let extra = if is_extended(self.status.version) {
            NEW_ACCOUNT_GAS
        } else {
            0
        };
        self.send_all("To new addresses", source, jobs.collect(), fee, extra)
    }

    /// Returns everything except for the highest possible fee.
    fn send_back(&mut self, accounts: &mut [Sender], home: Address) -> Result<Phase> {
        let balances = accounts.iter().map(|a| self.balance(a.account.address()));
        let balances = balances.collect::<Result<Vec<_>>>()?;
        let smallest = balances.iter().min().copied();
        let first = accounts.iter().any(|account| account.first);
        let fee = self.fee(accounts.len(), first, smallest)?;
        let jobs = accounts.iter().zip(balances).enumerate();
        let jobs = jobs.map(|(index, (account, balance))| {
            let gas = transfer_gas(&self.rules(), account.first);
            let reserve = fee.max.checked_mul(gas);
            let value = reserve.and_then(|reserve| balance.checked_sub(reserve));
            let value = value.context("the amount per address does not cover the fees")?;
            Ok((index, home, value))
        });
        let jobs = jobs.collect::<Result<Vec<_>>>()?;
        self.send_all("Back again", accounts, jobs, fee, 0)
    }

    /// A price that is still enough after this phase has filled all its blocks,
    /// each of which raises the base fee by up to 1/8. Takes at most half of
    /// `balance`. If the base fee rises further, transactions wait until it falls.
    fn fee(&self, transactions: usize, first: bool, balance: Option<Amount>) -> Result<Fee> {
        let rules = self.rules();
        let gas = transfer_gas(&rules, first);
        let per_block = (rules.gas_limit / gas).max(1);
        let blocks = (transactions as u64).div_ceil(per_block) + 2;
        let base = self.base_fee()?;
        let limit = balance.map_or(Amount::ONE_KISI.units(), |b| b.units() / 2) / u128::from(gas);
        let mut max = base.units();
        for _ in 0..blocks {
            max = (max.saturating_mul(9) / 8 + 1).min(limit);
        }
        ensure!(
            max > base.units(),
            "fees are too high right now. Wait a few minutes or raise --amount"
        );
        Ok(Fee {
            max: Amount::from_units(max),
            tip: Amount::from_units(base.units() / 10),
        })
    }

    /// Sends all jobs, each with the number of its sender, as fast as the nodes
    /// accept them, and waits until all are in blocks.
    fn send_all(
        &mut self,
        name: &'static str,
        senders: &mut [Sender],
        jobs: Vec<(usize, Address, Amount)>,
        fee: Fee,
        extra_gas: u64,
    ) -> Result<Phase> {
        let rules = self.rules();
        // For each transaction, like everywhere else
        self.api
            .check_fee(fee.max, transfer_gas(&rules, true) + extra_gas)?;
        let mut phase = Phase {
            name,
            transactions: jobs.len(),
            fees: Amount::ZERO,
            highest_base_fee: Amount::ZERO,
            delays: Vec::new(),
            blocks: Vec::new(),
        };
        let mut per_sender = vec![0; senders.len()];
        // Id to sender, gas and the moment of sending
        let mut waiting: BTreeMap<String, (usize, u64, Instant)> = BTreeMap::new();
        let mut jobs = jobs.into_iter().peekable();
        let mut progress = Instant::now();
        while jobs.peek().is_some() || !waiting.is_empty() {
            let mut sent = 0;
            while sent < BURST && waiting.len() < MAX_WAITING {
                let free = |job: &(usize, _, _)| per_sender[job.0] < MAX_PER_SENDER;
                let Some((index, to, value)) = jobs.next_if(free) else {
                    break;
                };
                let sender = &mut senders[index];
                let position = Position {
                    chain_id: self.status.chain_id,
                    nonce: sender.nonce,
                    first: sender.first,
                };
                let gas = transfer_gas(&rules, sender.first) + extra_gas;
                let started = Instant::now();
                let tx = transfer(&sender.account, position, gas, (to, value), fee, &random());
                let signed = Instant::now();
                self.signing += signed - started;
                let id = self.api.submit(&tx)?;
                self.submitting += signed.elapsed();
                waiting.insert(id, (index, gas, signed));
                per_sender[index] += 1;
                sender.nonce += 1;
                sender.first = false;
                sent += 1;
            }
            if sent < BURST {
                std::thread::sleep(POLL);
            }
            for block in self.new_blocks()? {
                let base: Amount = block.base_fee.parse()?;
                let mut ours = 0;
                for id in &block.transactions {
                    let Some((index, gas, sent)) = waiting.remove(id) else {
                        continue;
                    };
                    ours += 1;
                    per_sender[index] -= 1;
                    phase.delays.push(sent.elapsed());
                    let price = base.checked_add(fee.tip).unwrap_or(fee.max).min(fee.max);
                    phase.fees = sum([Some(phase.fees), price.checked_mul(gas)]
                        .into_iter()
                        .flatten());
                }
                if ours > 0 {
                    progress = Instant::now();
                    phase.blocks.push((block.slot, ours));
                    phase.highest_base_fee = phase.highest_base_fee.max(base);
                    println!(
                        "  {name}: block {} has {ours}, {} of {} done",
                        block.height,
                        phase.delays.len(),
                        phase.transactions
                    );
                }
            }
            ensure!(progress.elapsed() < self.patience(), NO_BLOCKS);
        }
        phase.delays.sort_unstable();
        Ok(phase)
    }

    fn new_blocks(&mut self) -> Result<Vec<BlockInfo>> {
        let newest = self.api.get::<BlockInfo>("/blocks/latest")?.height;
        let heights = self.height + 1..=newest;
        self.height = self.height.max(newest);
        heights
            .map(|height| self.api.get(&format!("/blocks/{height}")))
            .collect()
    }

    fn summary(&self, phases: &[Phase]) {
        println!("\nResults");
        let slot_seconds = self.status.slot_seconds;
        for phase in phases {
            println!("  {:<21} {}", phase.name, phase.describe(slot_seconds));
        }
        let transactions: usize = phases.iter().map(|phase| phase.transactions).sum();
        let seconds: u64 = phases.iter().map(|phase| phase.seconds(slot_seconds)).sum();
        let blocks = phases.iter().flat_map(|phase| &phase.blocks);
        let fullest = blocks.map(|(_, ours)| *ours).max().unwrap_or(0);
        let fees = sum(phases.iter().map(|phase| phase.fees));
        let base_fees = phases.iter().map(|phase| phase.highest_base_fee);
        let rate = |count: usize, time: Duration| count as f64 / time.as_secs_f64().max(1e-9);
        println!(
            "\n  Average        {:.2} TPS ({transactions} transactions in {seconds} seconds)",
            transactions as f64 / seconds.max(1) as f64
        );
        println!(
            "  Fullest block  {fullest} transactions, or {:.2} TPS",
            fullest as f64 / slot_seconds as f64
        );
        println!(
            "  Fees           {fees} KISI, the base fee rose to {} per gas",
            base_fees.max().unwrap_or_default()
        );
        println!(
            "  This computer  signs {:.0} per second, the node accepts {:.0} per second",
            rate(transactions, self.signing),
            rate(transactions, self.submitting)
        );
        println!("  Last block     {}", self.height);
    }
}

fn sum(amounts: impl IntoIterator<Item = Amount>) -> Amount {
    let add = |sum: Amount, amount| sum.checked_add(amount).unwrap_or(sum);
    amounts.into_iter().fold(Amount::ZERO, add)
}

impl Phase {
    /// From the start of the first block's slot to the end of the last one's.
    fn seconds(&self, slot_seconds: u64) -> u64 {
        match (self.blocks.first(), self.blocks.last()) {
            (Some((first, _)), Some((last, _))) => (last - first + 1) * slot_seconds,
            _ => 0,
        }
    }

    fn describe(&self, slot_seconds: u64) -> String {
        let seconds = self.seconds(slot_seconds);
        let delay = |percent: usize| {
            let index = (self.delays.len() * percent / 100).min(self.delays.len() - 1);
            self.delays[index].as_secs_f64()
        };
        format!(
            "{} transactions, {} blocks, {seconds} seconds, {:.2} TPS, confirmed in {:.1} seconds (95%: {:.1})",
            self.transactions,
            self.blocks.len(),
            self.transactions as f64 / seconds.max(1) as f64,
            delay(50),
            delay(95)
        )
    }
}
