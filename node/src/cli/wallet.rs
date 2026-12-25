use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::Subcommand;
use kisi_chain::{Fee, Position, genesis_file, hex, hex_address, parse_address, sign};
use kisi_core::{
    Action, Amount, Transaction,
    wallet::{Account, MIN_PASSWORD_CHARS, SeedPhrase, Vault, VaultError, VaultRandomness},
};
use kisinode::{
    Explain,
    api::{AccountInfo, ApiError, Submitted},
    random,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::contract;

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
    /// Menampilkan kunci publik, untuk didaftarkan sebagai validator.
    Key { file: PathBuf },
    /// Mengirim KISI.
    Send {
        file: PathBuf,
        /// Alamat penerima, berawalan kisi1 atau 0x.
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
        Command::Key { file } => {
            println!("{}", genesis_file::key_to_text(&open(&file)?.public_key()));
            Ok(())
        }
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
    Ok(Account::new(&open_phrase(file)?, 0, 0))
}

/// Asks for the password and returns the words that all accounts come from.
pub fn open_phrase(file: &Path) -> Result<SeedPhrase> {
    let bytes =
        std::fs::read(file).with_context(|| format!("tidak bisa membaca {}", file.display()))?;
    let vault = Vault::decode(&bytes).map_err(explain_vault)?;
    let password = match password_from_environment() {
        Some(password) => password,
        None => prompt(&format!("Password {}: ", file.display()))?,
    };
    vault.open(&password).map_err(explain_vault)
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
    println!("        {}", hex_address(address));
    let info: AccountInfo = api.get(&format!("/accounts/{address}"))?;
    println!("Saldo:  {} KISI", info.balance);
    Ok(())
}

fn send(file: &Path, to: &str, amount: &str, api: &Api) -> Result<()> {
    let to = parse_address(to).map_err(|error| anyhow!(error.explain()))?;
    let value: Amount = amount
        .parse()
        .map_err(|error: kisi_core::AmountError| anyhow!(error.explain()))?;
    let input = Vec::new();
    execute(file, Action::Call { to, value, input }, api)?;
    Ok(())
}

/// What the node says about the next transaction of an account.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Prepared {
    chain_id: String,
    nonce: String,
    needs_public_key: bool,
    gas: String,
    max_fee_per_gas: String,
    max_priority_fee_per_gas: String,
}

/// Signs and sends a transaction, and waits until it is in a block. Returns the
/// receipt in the format of Ethereum.
pub fn execute(file: &Path, action: Action, api: &Api) -> Result<Value> {
    let account = open(file)?;
    let mut call = json!({
        "from": hex_address(account.address()),
        "value": format!("{:#x}", action.value().units()),
    });
    let input = match &action {
        Action::Call { to, input, .. } => {
            call["to"] = hex_address(*to).into();
            input
        }
        Action::Create { init_code, .. } => init_code,
        Action::RotateKey { .. } => bail!("belum didukung"),
    };
    call["input"] = format!("0x{}", hex(input)).into();
    let prepared: Prepared = api.rpc("kisi_prepareTransaction", json!([call]))?;

    let number = |text: &str| {
        let number = text
            .strip_prefix("0x")
            .map(|text| u128::from_str_radix(text, 16));
        number.and_then(Result::ok).context("jawaban node rusak")
    };
    let position = Position {
        chain_id: number(&prepared.chain_id)?.try_into()?,
        nonce: number(&prepared.nonce)?.try_into()?,
        first: prepared.needs_public_key,
    };
    let fee = Fee {
        max: Amount::from_units(number(&prepared.max_fee_per_gas)?),
        tip: Amount::from_units(number(&prepared.max_priority_fee_per_gas)?),
    };
    let gas_limit = number(&prepared.gas)?.try_into()?;
    let tx = sign(&account, position, action, gas_limit, fee, &random());

    let id = api.submit(&tx)?;
    println!("Transaksi {id}");
    print!("Menunggu masuk blok...");
    std::io::stdout().flush()?;
    let started = std::time::Instant::now();
    while started.elapsed() < WAIT {
        let receipt: Value = api.rpc("eth_getTransactionReceipt", json!([format!("0x{id}")]))?;
        if !receipt.is_null() {
            let of = |name: &str| number(receipt[name].as_str().unwrap_or_default());
            println!(" masuk blok {}.", of("blockNumber")?);
            ensure!(
                of("status")? == 1,
                "transaksinya gagal di dalam kontrak, dan hanya biaya gas yang terpakai"
            );
            return Ok(receipt);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!();
    bail!("belum masuk blok setelah {} detik", WAIT.as_secs())
}

impl Api {
    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.read(AGENT.get(format!("{}{path}", self.node)).call())
    }

    /// Returns the id of the transaction.
    pub fn submit(&self, tx: &Transaction) -> Result<String> {
        let request = AGENT.post(format!("{}/transactions", self.node));
        let submitted: Submitted = self.read(request.send(&tx.encode()[..]))?;
        Ok(submitted.id)
    }

    /// Calls a method of the JSON-RPC interface.
    pub fn rpc<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T> {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let response = AGENT.post(format!("{}/rpc", self.node)).send_json(request);
        let mut response: Value = self.read(response)?;
        let error = &response["error"];
        if let Some(message) = error["message"].as_str() {
            let error = error["data"].as_str().and_then(contract::explain_error);
            match (message.strip_prefix("execution reverted"), error) {
                (Some(""), Some(error)) => bail!("kontrak menolak: {error}"),
                (Some(reason), _) => bail!("kontrak menolak{reason}"),
                (None, _) => bail!("node menolak: {message}"),
            }
        }
        Ok(serde_json::from_value(response["result"].take())?)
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

/// Shared, so that many requests in a row use the same connection.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        // Errors carry a message in their body, so treat them as responses
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
});
