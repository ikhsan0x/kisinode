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
const NO_BLOCKS: &str = "transaksi tidak kunjung masuk blok. Pastikan node ini terhubung ke \
                         jaringan, lalu ambil koinnya kembali dengan --collect";

#[derive(clap::Args)]
pub struct Options {
    /// Wallet alamat sumber. Jangan dipakai mengirim selama pengujian.
    #[arg(long)]
    wallet: PathBuf,
    /// Jumlah alamat baru.
    #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u32).range(1..=1000))]
    accounts: u32,
    /// KISI untuk setiap alamat. Hampir semuanya kembali.
    #[arg(long, default_value = "1")]
    amount: String,
    /// Berapa kali bolak-balik.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=1000))]
    rounds: u32,
    /// Hanya mengembalikan koin yang tertinggal dari pengujian yang terputus.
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
        "node ini masih menyusul jaringan. Coba lagi setelah selesai"
    );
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
    println!("Alamat sumber: {home}");
    println!("Saldo:         {before} KISI");

    let (next, mut left) = bench.used_accounts(&phrase)?;
    if !left.is_empty() {
        println!(
            "Mengembalikan koin yang tertinggal di {} alamat...",
            left.len()
        );
        bench.send_back(&mut left, home)?;
    }
    if options.collect {
        println!("Saldo sekarang: {} KISI", bench.balance(home)?);
        return Ok(());
    }

    let total = amount.checked_mul(options.accounts.into());
    ensure!(
        total.is_some_and(|total| total < before),
        "saldo tidak cukup untuk {} alamat x {amount} KISI",
        options.accounts
    );
    println!(
        "\n{} alamat baru x {amount} KISI, {} kali bolak-balik: {} transaksi",
        options.accounts,
        options.rounds,
        2 * options.accounts * options.rounds
    );
    println!("Aman dihentikan dengan Ctrl+C. Ambil sisanya dengan --collect.\n");

    let accounts = (next..).take(options.accounts as usize);
    let accounts = accounts.map(|index| bench.sender(Account::new(&phrase, index, 0)));
    let mut accounts = accounts.collect::<Result<Vec<_>>>()?;
    let mut phases = Vec::new();
    for round in 1..=options.rounds {
        if options.rounds > 1 {
            println!("Putaran {round} dari {}", options.rounds);
        }
        phases.push(bench.send_out(&mut source, &accounts, amount)?);
        phases.push(bench.send_back(&mut accounts, home)?);
    }
    bench.summary(&phases);
    let left = accounts.iter().map(|a| bench.balance(a.account.address()));
    let left = left.collect::<Result<Vec<_>>>()?;
    println!("\nSaldo sekarang: {} KISI", bench.balance(home)?);
    println!(
        "Tertinggal:     {} KISI di alamat uji, dari cadangan biaya yang tidak terpakai",
        sum(left)
    );
    println!("Ambil lagi beberapa menit kemudian dengan --collect, saat biaya sudah turun.");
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
        Err(anyhow!("semua alamat uji sudah terpakai"))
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
        self.send_all("Kirim ke alamat baru", source, jobs.collect(), fee)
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
            let value = value.context("jumlah per alamat terlalu kecil untuk biaya jaringan")?;
            Ok((index, home, value))
        });
        let jobs = jobs.collect::<Result<Vec<_>>>()?;
        self.send_all("Kirim balik", accounts, jobs, fee)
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
            "biaya jaringan sedang terlalu tinggi. Tunggu beberapa menit atau naikkan --amount"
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
    ) -> Result<Phase> {
        let rules = self.rules();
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
                let started = Instant::now();
                let tx = transfer(
                    &sender.account,
                    position,
                    &rules,
                    (to, value),
                    fee,
                    &random(),
                );
                let signed = Instant::now();
                self.signing += signed - started;
                let id = self.api.submit(&tx)?;
                self.submitting += signed.elapsed();
                let gas = transfer_gas(&rules, sender.first);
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
                        "  {name}: blok {} memuat {ours}, sudah {} dari {}",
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
        println!("\nHasil");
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
            "\n  Rata-rata      {:.2} TPS ({transactions} transaksi dalam {seconds} detik)",
            transactions as f64 / seconds.max(1) as f64
        );
        println!(
            "  Blok terpadat  {fullest} transaksi, setara {:.2} TPS",
            fullest as f64 / slot_seconds as f64
        );
        println!(
            "  Biaya          {fees} KISI, biaya dasar naik sampai {} per gas",
            base_fees.max().unwrap_or_default()
        );
        println!(
            "  Komputer ini   menandatangani {:.0}/detik, node menerima {:.0}/detik",
            rate(transactions, self.signing),
            rate(transactions, self.submitting)
        );
        println!("  Blok terakhir  {}", self.height);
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
            "{} transaksi, {} blok, {seconds} detik, {:.2} TPS, konfirmasi {:.1} detik (95%: {:.1})",
            self.transactions,
            self.blocks.len(),
            self.transactions as f64 / seconds.max(1) as f64,
            delay(50),
            delay(95)
        )
    }
}
