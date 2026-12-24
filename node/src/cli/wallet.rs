use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::Subcommand;
use kisi_core::{
    Action, Address, Amount, Rules, Transaction, TransactionBody,
    ledger::intrinsic_gas,
    wallet::{Account, MIN_PASSWORD_CHARS, SeedPhrase, Vault, VaultError, VaultRandomness},
};
use kisinode::{
    Explain,
    api::{AccountInfo, ApiError, Status, Submitted, TransactionInfo},
    random,
};
use serde::de::DeserializeOwned;
use zeroize::Zeroizing;

/// For scripts. Other programs of the same user can read it, so people should
/// type the password instead.
const PASSWORD_VARIABLE: &str = "KISINODE_PASSWORD";

/// How long `send` waits for the transaction to be included.
const WAIT: Duration = Duration::from_secs(60);

#[derive(Subcommand)]
pub enum Command {
    /// Membuat wallet baru dan menampilkan 24 kata rahasianya.
    Create { file: PathBuf },
    /// Memulihkan wallet dari 24 kata.
    Restore { file: PathBuf },
    /// Menampilkan alamat dan saldo.
    Show {
        file: PathBuf,
        #[command(flatten)]
        api: Api,
    },
    /// Mengirim KISI.
    Send {
        file: PathBuf,
        /// Alamat penerima, berawalan kisi1.
        to: String,
        /// Jumlah dalam KISI, misalnya 1.5.
        amount: String,
        #[command(flatten)]
        api: Api,
    },
}

#[derive(clap::Args)]
pub struct Api {
    /// Alamat API node.
    #[arg(long, default_value = "http://127.0.0.1:5474")]
    node: String,
}

pub fn run(command: Command) -> Result<()> {
    match command {
        Command::Create { file } => create(&file),
        Command::Restore { file } => restore(&file),
        Command::Show { file, api } => show(&file, &api),
        Command::Send {
            file,
            to,
            amount,
            api,
        } => send(&file, &to, &amount, &api),
    }
}

fn create(file: &Path) -> Result<()> {
    let phrase = SeedPhrase::from_entropy(&Zeroizing::new(random()));
    save(file, &phrase)?;
    println!("Tulis 24 kata ini di kertas dan simpan di tempat aman:\n");
    let words: Vec<&str> = phrase.words().collect();
    for (row, line) in words.chunks(4).enumerate() {
        let cells = line.iter().enumerate();
        let cells = cells.map(|(i, word)| format!("{:>2}. {word:<10}", row * 4 + i + 1));
        println!("  {}", cells.collect::<Vec<_>>().join(""));
    }
    println!("\nSiapa pun yang tahu kata-kata ini bisa mengambil semua koin Anda.");
    println!("Jika password lupa, hanya kata-kata ini yang bisa memulihkan wallet.\n");
    println!("Alamat: {}", Account::new(&phrase, 0, 0).address());
    Ok(())
}

fn restore(file: &Path) -> Result<()> {
    let text = Zeroizing::new(rpassword::prompt_password("Ketik 24 kata: ")?);
    let phrase = SeedPhrase::parse(&text).map_err(|error| {
        use kisi_core::wallet::PhraseError::*;
        match error {
            WrongWordCount(count) => anyhow!("harus 24 kata, yang diketik {count}"),
            UnknownWord(index) => anyhow!("kata ke-{} tidak ada di daftar", index + 1),
            WrongChecksum => anyhow!("ada kata yang salah atau tertukar"),
        }
    })?;
    save(file, &phrase)?;
    println!("Alamat: {}", Account::new(&phrase, 0, 0).address());
    Ok(())
}

fn save(file: &Path, phrase: &SeedPhrase) -> Result<()> {
    // Checked first, so that nobody types a password for nothing
    ensure!(!file.exists(), "{} sudah ada", file.display());
    let password = match password_from_environment() {
        Some(password) => password,
        None => {
            let first = prompt("Password baru: ")?;
            ensure!(first == prompt("Ulangi password: ")?, "password tidak sama");
            first
        }
    };
    let randomness = VaultRandomness {
        salt: random(),
        nonce: random(),
    };
    let vault = Vault::seal(phrase, &password, randomness).map_err(explain_vault)?;

    let mut options = std::fs::OpenOptions::new();
    // Never overwrites, even if another program was faster
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut output = options
        .open(file)
        .with_context(|| format!("tidak bisa membuat {}", file.display()))?;
    output.write_all(&vault.encode())?;
    // The words are shown next, so the file must really exist by then
    output.sync_all()?;
    Ok(())
}

/// Asks for the password and opens the first account of a wallet.
pub fn open(file: &Path) -> Result<Account> {
    let bytes =
        std::fs::read(file).with_context(|| format!("tidak bisa membaca {}", file.display()))?;
    let vault = Vault::decode(&bytes).map_err(explain_vault)?;
    let password = match password_from_environment() {
        Some(password) => password,
        None => prompt(&format!("Password {}: ", file.display()))?,
    };
    let phrase = vault.open(&password).map_err(explain_vault)?;
    Ok(Account::new(&phrase, 0, 0))
}

fn password_from_environment() -> Option<Zeroizing<String>> {
    std::env::var(PASSWORD_VARIABLE).ok().map(Zeroizing::new)
}

fn prompt(text: &str) -> Result<Zeroizing<String>> {
    Ok(Zeroizing::new(rpassword::prompt_password(text)?))
}

fn explain_vault(error: VaultError) -> anyhow::Error {
    match error {
        VaultError::PasswordTooShort => {
            anyhow!("password minimal {MIN_PASSWORD_CHARS} karakter")
        }
        VaultError::Malformed => anyhow!("berkas ini bukan wallet Kisinode"),
        VaultError::WrongPassword => anyhow!("password salah, atau berkas wallet rusak"),
        VaultError::OutOfMemory => anyhow!("memori perangkat tidak cukup"),
    }
}

fn show(file: &Path, api: &Api) -> Result<()> {
    let address = open(file)?.address();
    println!("Alamat: {address}");
    let info: AccountInfo = api.get(&format!("/accounts/{address}"))?;
    println!("Saldo:  {} KISI", info.balance);
    Ok(())
}

fn send(file: &Path, to: &str, amount: &str, api: &Api) -> Result<()> {
    let to: Address = to
        .parse()
        .map_err(|error: kisi_core::AddressError| anyhow!(error.explain()))?;
    let value: Amount = amount
        .parse()
        .map_err(|error: kisi_core::AmountError| anyhow!(error.explain()))?;
    let account = open(file)?;
    let status: Status = api.get("/status")?;
    let info: AccountInfo = api.get(&format!("/accounts/{}", account.address()))?;

    let base_fee: Amount = status.base_fee.parse()?;
    let tip = Amount::from_units(base_fee.units() / 10);
    // Still valid if the base fee doubles before the transaction is included.
    // Only the actual base fee plus the tip is charged
    let max_fee = base_fee
        .checked_mul(2)
        .and_then(|fee| fee.checked_add(tip))
        .context("biaya terlalu besar")?;
    let sign = |gas_limit| {
        let body = TransactionBody {
            chain_id: status.chain_id,
            nonce: info.next_nonce,
            sender: account.address(),
            gas_limit,
            max_fee_per_gas: max_fee,
            max_tip_per_gas: tip,
            action: Action::Call {
                to,
                value,
                input: Vec::new(),
            },
        };
        account.sign(body, info.needs_public_key, &random())
    };
    // The size does not depend on the gas limit, so a first try reveals it
    let rules = Rules {
        gas_per_byte: status.gas_per_byte,
        ..Rules::default()
    };
    let tx = sign(intrinsic_gas(&rules, sign(0).encode().len()));

    let id = api.submit(&tx)?;
    println!("Transaksi {id}");
    print!("Menunggu masuk blok...");
    std::io::stdout().flush()?;
    let started = std::time::Instant::now();
    while started.elapsed() < WAIT {
        let info: TransactionInfo = api.get(&format!("/transactions/{id}"))?;
        if let Some(height) = info.height {
            println!(" masuk blok {height}.");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!();
    bail!("belum masuk blok setelah {} detik", WAIT.as_secs())
}

impl Api {
    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.read(agent().get(format!("{}{path}", self.node)).call())
    }

    fn submit(&self, tx: &Transaction) -> Result<String> {
        let request = agent().post(format!("{}/transactions", self.node));
        let submitted: Submitted = self.read(request.send(&tx.encode()[..]))?;
        Ok(submitted.id)
    }

    fn read<T: DeserializeOwned>(
        &self,
        response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<T> {
        let mut response =
            response.with_context(|| format!("node di {} tidak bisa dihubungi", self.node))?;
        if response.status().is_success() {
            Ok(response.body_mut().read_json()?)
        } else {
            let error: ApiError = response.body_mut().read_json()?;
            bail!(error.message)
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        // Errors carry a message in their body, so treat them as responses
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}
