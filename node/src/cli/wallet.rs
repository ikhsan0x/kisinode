use std::{
    io::Write,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::Subcommand;
use kisi_chain::{Fee, Position, genesis_file, hex, hex_address, parse_address, sign};
use kisi_core::{
    Action, Address, Amount, AmountError, MAX_STEPS, Step, Transaction,
    evm::address_of_new_contract,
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

use super::{contract, serve};

/// For scripts. Other programs of the same user can read it, so people should
/// type the password instead.
const PASSWORD_VARIABLE: &str = "KISINODE_PASSWORD";
/// For services: the path of a file with the password, which only they can read.
const PASSWORD_FILE_VARIABLE: &str = "KISINODE_PASSWORD_FILE";

/// Highest possible fee in KISI that is signed without `--max-fee`. A usual transaction
/// costs far less than one.
const MAX_FEE: &str = "10";

/// How long `send` waits for the transaction to be included.
const WAIT: Duration = Duration::from_secs(60);

#[derive(Subcommand)]
pub enum Command {
    /// Make a new wallet and show its 24 secret words.
    Create { file: PathBuf },
    /// Restore a wallet from its 24 words.
    Restore { file: PathBuf },
    /// Show the address and the balance.
    Show {
        file: PathBuf,
        #[command(flatten)]
        api: Api,
    },
    /// Show the public key, which makes a validator known to a new network.
    Key { file: PathBuf },
    /// Send KISI.
    Send {
        file: PathBuf,
        /// Address of the receiver. Starts with kisi or 0x.
        to: String,
        /// Amount in KISI, such as 1.5.
        amount: String,
        #[command(flatten)]
        api: Api,
    },
    /// Send KISI to up to 16 people with one signature. Either all get theirs, or nobody.
    SendMany {
        file: PathBuf,
        /// Such as kisiABC...=1.5, one for each receiver.
        #[arg(required = true, value_name = "ADDRESS=AMOUNT")]
        payments: Vec<String>,
        #[command(flatten)]
        api: Api,
    },
}

#[derive(clap::Args)]
pub struct Api {
    /// Address of the API of a node.
    #[arg(long, default_value = "http://127.0.0.1:5474")]
    pub node: String,
    /// Sign for the network with this number. Needed if the node is on another computer
    /// and its network is not the public one.
    #[arg(long, value_name = "N")]
    chain_id: Option<u64>,
    /// Sign a transaction that can cost up to this many KISI in fees, instead of 10.
    #[arg(long, value_name = "KISI")]
    max_fee: Option<Amount>,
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
        Command::SendMany {
            file,
            payments,
            api,
        } => send_many(&file, &payments, &api),
    }
}

fn create(file: &Path) -> Result<()> {
    let phrase = SeedPhrase::from_entropy(&Zeroizing::new(random()));
    save(file, &phrase)?;
    println!("Write these 24 words on paper and keep them in a safe place:\n");
    let words: Vec<&str> = phrase.words().collect();
    for (row, line) in words.chunks(4).enumerate() {
        let cells = line.iter().enumerate();
        let cells = cells.map(|(i, word)| format!("{:>2}. {word:<10}", row * 4 + i + 1));
        println!("  {}", cells.collect::<Vec<_>>().join(""));
    }
    println!("\nAnybody who knows these words can take all of your coins.");
    println!("If you forget the password, only these words can restore the wallet.\n");
    println!("Address: {}", Account::new(&phrase, 0, 0).address());
    Ok(())
}

fn restore(file: &Path) -> Result<()> {
    let text = Zeroizing::new(rpassword::prompt_password("Type the 24 words: ")?);
    let phrase = SeedPhrase::parse(&text).map_err(|error| {
        use kisi_core::wallet::PhraseError::*;
        match error {
            WrongWordCount(count) => anyhow!("24 words are needed, but {count} were typed"),
            UnknownWord(index) => anyhow!("word {} is not in the list", index + 1),
            WrongChecksum => anyhow!("a word is wrong, or two have changed places"),
        }
    })?;
    save(file, &phrase)?;
    println!("Address: {}", Account::new(&phrase, 0, 0).address());
    Ok(())
}

fn save(file: &Path, phrase: &SeedPhrase) -> Result<()> {
    // Checked first, so that nobody types a password for nothing
    ensure!(!file.exists(), "{} exists already", file.display());
    let password = match password_from_environment()? {
        Some(password) => password,
        None => {
            let first = prompt("New password: ")?;
            ensure!(
                first == prompt("Repeat the password: ")?,
                "the passwords are different"
            );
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
        .with_context(|| format!("cannot create {}", file.display()))?;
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
    let bytes = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    let vault = Vault::decode(&bytes).map_err(explain_vault)?;
    let password = match password_from_environment()? {
        Some(password) => password,
        None => prompt(&format!("Password {}: ", file.display()))?,
    };
    vault.open(&password).map_err(explain_vault)
}

fn password_from_environment() -> Result<Option<Zeroizing<String>>> {
    if let Ok(password) = std::env::var(PASSWORD_VARIABLE) {
        return Ok(Some(Zeroizing::new(password)));
    }
    let Some(path) = std::env::var_os(PASSWORD_FILE_VARIABLE).map(PathBuf::from) else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read the password in {}", path.display()))?;
    #[cfg(unix)]
    warn_if_others_can_read(&path);
    let text = Zeroizing::new(text);
    // Editors and `echo` end the file with a new line, which is not meant
    let line = text.strip_suffix('\n').unwrap_or(&text);
    let line = line.strip_suffix('\r').unwrap_or(line);
    Ok(Some(Zeroizing::new(line.to_owned())))
}

#[cfg(unix)]
fn warn_if_others_can_read(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).map(|found| found.permissions().mode());
    if mode.is_ok_and(|mode| mode & 0o044 != 0) {
        eprintln!(
            "Warning: other users can read the password in {0}. Only its owner should: \
             chmod 600 {0}",
            path.display()
        );
    }
}

fn prompt(text: &str) -> Result<Zeroizing<String>> {
    Ok(Zeroizing::new(rpassword::prompt_password(text)?))
}

fn explain_vault(error: VaultError) -> anyhow::Error {
    match error {
        VaultError::PasswordTooShort => {
            anyhow!("the password needs at least {MIN_PASSWORD_CHARS} characters")
        }
        VaultError::Malformed => anyhow!("this file is not a Kisinode wallet"),
        VaultError::WrongPassword => anyhow!("the password is wrong, or the file is damaged"),
        VaultError::OutOfMemory => anyhow!("this device does not have enough memory"),
    }
}

fn show(file: &Path, api: &Api) -> Result<()> {
    let address = open(file)?.address();
    println!("Address: {address}");
    println!("         {}", hex_address(address));
    let info: AccountInfo = api.get(&format!("/accounts/{address}"))?;
    println!("Balance: {} KISI", info.balance);
    Ok(())
}

fn send(file: &Path, to: &str, amount: &str, api: &Api) -> Result<()> {
    let Step { to, value, input } = payment(to, amount)?;
    execute(file, Action::Call { to, value, input }, api)?;
    Ok(())
}

fn send_many(file: &Path, payments: &[String], api: &Api) -> Result<()> {
    ensure!(
        payments.len() <= MAX_STEPS,
        "one transaction can pay {MAX_STEPS} people at most"
    );
    let steps = payments.iter().map(|text| {
        let (to, amount) = text
            .split_once('=')
            .with_context(|| format!("{text} is not of the form ADDRESS=AMOUNT"))?;
        payment(to, amount).with_context(|| text.clone())
    });
    let steps = steps.collect::<Result<_>>()?;
    execute(file, Action::Batch { steps }, api)?;
    Ok(())
}

fn payment(to: &str, amount: &str) -> Result<Step> {
    let value: Result<Amount, AmountError> = amount.parse();
    Ok(Step {
        to: parse_address(to).map_err(|error| anyhow!(error.explain()))?,
        value: value.map_err(|error| anyhow!(error.explain()))?,
        input: Vec::new(),
    })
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
/// address that a new contract gets. It follows from what was signed, so that the node cannot
/// name another one.
pub fn execute(file: &Path, action: Action, api: &Api) -> Result<Address> {
    let account = open(file)?;
    let call = json!({
        "from": hex_address(account.address()),
        "action": format!("0x{}", hex(&borsh::to_vec(&action)?)),
    });
    let prepared: Prepared = api.rpc("kisi_prepareTransaction", json!([call]))?;

    let number = |text: &str| {
        let number = text
            .strip_prefix("0x")
            .map(|text| u128::from_str_radix(text, 16));
        number
            .and_then(Result::ok)
            .context("the answer of the node is damaged")
    };
    let chain_id = number(&prepared.chain_id)?.try_into()?;
    api.check_chain(chain_id)?;
    let position = Position {
        chain_id,
        nonce: number(&prepared.nonce)?.try_into()?,
        first: prepared.needs_public_key,
    };
    let mut fee = Fee {
        max: Amount::from_units(number(&prepared.max_fee_per_gas)?),
        tip: Amount::from_units(number(&prepared.max_priority_fee_per_gas)?),
    };
    if action.is_free() {
        (fee.max, fee.tip) = (Amount::ZERO, Amount::ZERO);
    }
    let gas_limit = number(&prepared.gas)?.try_into()?;
    api.check_fee(fee.max, gas_limit)?;
    let created = address_of_new_contract(account.address(), position.nonce);
    let tx = sign(&account, position, action, gas_limit, fee, &random());

    let id = api.submit(&tx)?;
    println!("Transaction {id}");
    print!("Waiting for a block...");
    std::io::stdout().flush()?;
    let started = std::time::Instant::now();
    while started.elapsed() < WAIT {
        let receipt: Value = api.rpc("eth_getTransactionReceipt", json!([format!("0x{id}")]))?;
        if !receipt.is_null() {
            let of = |name: &str| number(receipt[name].as_str().unwrap_or_default());
            println!(" in block {}.", of("blockNumber")?);
            ensure!(
                of("status")? == 1,
                "the transaction failed inside the contract, and only the gas was paid"
            );
            return Ok(created);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!();
    bail!("still not in a block after {} seconds", WAIT.as_secs())
}

impl Api {
    /// A signature counts on the network that it names, and the node is the one who names
    /// it here. So a node on another computer must not be able to choose.
    pub fn check_chain(&self, chain_id: u64) -> Result<()> {
        let expected = match self.chain_id {
            Some(number) => number,
            // Whoever runs on this computer is trusted, test networks included
            None if is_local(&self.node) => return Ok(()),
            None => serve::public_chain_id()?,
        };
        ensure!(
            chain_id == expected,
            "the node at {} belongs to network {chain_id}, not {expected}. If you mean to \
             sign for network {chain_id}, add --chain-id {chain_id}",
            self.node
        );
        Ok(())
    }

    /// The node also suggests the price and the gas.
    pub fn check_fee(&self, price: Amount, gas_limit: u64) -> Result<()> {
        let most = match self.max_fee {
            Some(amount) => amount,
            None => MAX_FEE.parse().map_err(|_| anyhow!("MAX_FEE is wrong"))?,
        };
        let fee = price.checked_mul(gas_limit);
        ensure!(
            fee.is_some_and(|fee| fee <= most),
            "the fee could be up to {} KISI, more than {most}. If that is right, raise \
             the limit with --max-fee",
            fee.map_or_else(|| "countless".to_owned(), |fee| fee.to_string())
        );
        Ok(())
    }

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
                (Some(""), Some(error)) => bail!("the contract refuses: {error}"),
                (Some(reason), _) => bail!("the contract refuses{}", plain(reason)),
                (None, _) => bail!("the node refuses: {}", plain(message)),
            }
        }
        Ok(serde_json::from_value(response["result"].take())?)
    }

    fn read<T: DeserializeOwned>(
        &self,
        response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<T> {
        let mut response =
            response.with_context(|| format!("cannot reach the node at {}", self.node))?;
        if response.status().is_success() {
            Ok(response.body_mut().read_json()?)
        } else {
            let error: ApiError = response.body_mut().read_json()?;
            bail!(plain(&error.message))
        }
    }
}

/// A text of a stranger, without anything that would control the terminal instead of being
/// shown.
pub fn plain(text: &str) -> String {
    let parts = text.chars().map(|c| {
        // Marks that change the direction of a text, or cannot be seen
        let is_hidden = matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}');
        if c.is_control() || is_hidden {
            c.escape_default().to_string()
        } else {
            c.to_string()
        }
    });
    parts.collect()
}

/// Whether the address of an API names this computer.
pub fn is_local(url: &str) -> bool {
    // The same type that the requests are made with, so both see the same host
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let Some(host) = uri.host() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn api(node: &str, chain_id: Option<u64>) -> Api {
        Api {
            node: node.to_owned(),
            chain_id,
            max_fee: None,
        }
    }

    /// Contracts choose their texts, and a terminal obeys some of them.
    #[test]
    fn texts_of_strangers_do_not_control_the_terminal() {
        let hostile = "a\u{1b}[2Jb\r\nc\u{202e}d\u{200b}";
        assert_eq!(plain(hostile), "a\\u{1b}[2Jb\\r\\nc\\u{202e}d\\u{200b}");
        assert_eq!(
            plain("Saldo tidak cukup é 你好"),
            "Saldo tidak cukup é 你好"
        );
    }

    #[test]
    fn only_a_node_on_this_computer_chooses_the_network() {
        let public = serve::public_chain_id().unwrap();
        let other = public + 1;
        for local in [
            "http://127.0.0.1:5474",
            "http://localhost:5474",
            "http://LOCALHOST",
            "http://[::1]:5474",
        ] {
            assert!(api(local, None).check_chain(other).is_ok(), "{local}");
            // Unless a number was named
            assert!(api(local, Some(public)).check_chain(other).is_err());
        }
        for remote in [
            "http://192.168.1.5:5474",
            "https://node.example.org",
            "http://127.0.0.1.example.org",
            "http://127.0.0.1@example.org",
            "http://localhost:5474@example.org",
            "http://[::2]:5474",
            "not a url",
        ] {
            assert!(api(remote, None).check_chain(other).is_err(), "{remote}");
            assert!(api(remote, None).check_chain(public).is_ok(), "{remote}");
            assert!(api(remote, Some(other)).check_chain(other).is_ok());
        }
    }

    #[test]
    fn a_high_fee_has_to_be_allowed() {
        let mut api = api("http://127.0.0.1:5474", None);
        let price = Amount::from_units(1_000_000_000_000);
        // Ten million gas at this price are ten KISI
        assert!(api.check_fee(price, 10_000_000).is_ok());
        assert!(api.check_fee(price, 10_000_001).is_err());
        assert!(api.check_fee(Amount::from_units(u128::MAX), 2).is_err());
        api.max_fee = Some("11".parse().unwrap());
        assert!(api.check_fee(price, 11_000_000).is_ok());
        assert!(api.check_fee(price, 11_000_001).is_err());
    }
}
