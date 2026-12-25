use std::path::{Path, PathBuf};

use alloy_dyn_abi::{DynSolType, DynSolValue, JsonAbiExt, Specifier};
use alloy_json_abi::{Function, JsonAbi, Param};
use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::Subcommand;
use kisi_chain::{hex, hex_address, parse_address, unhex_vec};
use kisi_core::{Action, Address, Amount};
use kisinode::Explain;
use serde_json::{Value, json};

use super::wallet::{self, Api};

#[derive(Subcommand)]
pub enum Command {
    /// Deploy a new contract.
    Deploy {
        /// File of the wallet that pays.
        wallet: PathBuf,
        /// Compiled contract: JSON of Foundry, Hardhat or solc, or bytecode in
        /// hex.
        code: PathBuf,
        /// Arguments of the constructor in order. Only works if the file has an ABI.
        arguments: Vec<String>,
        #[command(flatten)]
        payment: Payment,
        #[command(flatten)]
        api: Api,
    },
    /// Call a function of a contract in a transaction, which costs gas.
    Call {
        /// File of the wallet that pays.
        wallet: PathBuf,
        /// Address of the contract. Starts with kisi or 0x.
        contract: String,
        /// Such as "transfer(address,uint256)".
        function: String,
        arguments: Vec<String>,
        #[command(flatten)]
        payment: Payment,
        #[command(flatten)]
        api: Api,
    },
    /// Read from a contract. Free, and needs no wallet.
    Read {
        /// Address of the contract. Starts with kisi or 0x.
        contract: String,
        /// Such as "balanceOf(address) returns (uint256)".
        function: String,
        arguments: Vec<String>,
        #[command(flatten)]
        api: Api,
    },
}

#[derive(clap::Args)]
pub struct Payment {
    /// KISI to send along.
    #[arg(long, default_value = "0")]
    value: String,
}

impl Payment {
    fn amount(&self) -> Result<Amount> {
        let amount = self.value.parse();
        amount.map_err(|error: kisi_core::AmountError| anyhow!(error.explain()))
    }
}

pub fn run(command: Command) -> Result<()> {
    match command {
        Command::Deploy {
            wallet,
            code,
            arguments,
            payment,
            api,
        } => deploy(&wallet, &code, &arguments, &payment, &api),
        Command::Call {
            wallet,
            contract,
            function,
            arguments,
            payment,
            api,
        } => {
            let to = address(&contract)?;
            let function = parse_function(&function)?;
            let action = Action::Call {
                to,
                value: payment.amount()?,
                input: function.abi_encode_input(&values(&function.inputs, &arguments)?)?,
            };
            // A call to nothing succeeds, which is almost never what was meant
            let code: String = api.rpc("eth_getCode", json!([hex_address(to), "latest"]))?;
            ensure!(code != "0x", "there is no contract at this address");
            wallet::execute(&wallet, action, &api)?;
            Ok(())
        }
        Command::Read {
            contract,
            function,
            arguments,
            api,
        } => read(&contract, &function, &arguments, &api),
    }
}

fn deploy(
    wallet: &Path,
    code: &Path,
    arguments: &[String],
    payment: &Payment,
    api: &Api,
) -> Result<()> {
    let text = std::fs::read(code).with_context(|| format!("cannot read {}", code.display()))?;
    let text = String::from_utf8(text).context("this file is not text")?;
    let mut compiled = Compiled::parse(&text)?;
    let inputs = match compiled.abi.as_ref().map(JsonAbi::constructor) {
        Some(Some(constructor)) => &constructor.inputs[..],
        Some(None) => &[],
        None => {
            ensure!(
                arguments.is_empty(),
                "this file has no ABI, so the arguments of the constructor cannot be read"
            );
            &[]
        }
    };
    let encoded = DynSolValue::Tuple(values(inputs, arguments)?).abi_encode_params();
    compiled.code.extend(encoded);
    let action = Action::Create {
        value: payment.amount()?,
        init_code: compiled.code,
    };
    let receipt = wallet::execute(wallet, action, api)?;
    let created = receipt["contractAddress"].as_str();
    let created = address(created.context("the node does not name the address of the contract")?)?;
    println!("Contract: {created}");
    println!("          {}", hex_address(created));
    Ok(())
}

fn read(contract: &str, function: &str, arguments: &[String], api: &Api) -> Result<()> {
    let contract = address(contract)?;
    let function = parse_function(function)?;
    let input = function.abi_encode_input(&values(&function.inputs, arguments)?)?;
    let call = json!({"to": hex_address(contract), "input": format!("0x{}", hex(&input))});
    let output: String = api.rpc("eth_call", json!([call, "latest"]))?;
    let bytes = output.strip_prefix("0x").and_then(unhex_vec);
    let bytes = bytes.context("the answer of the node is damaged")?;
    ensure!(
        !bytes.is_empty() || function.outputs.is_empty(),
        "no answer. Maybe there is no contract at this address"
    );
    if function.outputs.is_empty() {
        println!("{output}");
        return Ok(());
    }
    let decoded = alloy_dyn_abi::FunctionExt::abi_decode_output(&function, &bytes);
    let decoded = decoded.context("the answer of the contract does not fit to `returns`")?;
    for value in &decoded {
        println!("{}", show(value));
    }
    Ok(())
}

/// Names an error that a contract has defined itself. Only those of the usual tokens
/// have a name here. For others, the code still helps to find it in the source.
pub fn explain_error(data: &str) -> Option<String> {
    const TOKEN: &str = include_str!("../../../contracts/build/Token.json");
    let bytes = unhex_vec(data.strip_prefix("0x")?)?;
    let (selector, values) = bytes.split_first_chunk::<4>()?;
    let abi = Compiled::parse(TOKEN).ok()?.abi?;
    let error = abi.errors().find(|error| error.selector() == *selector);
    let known = error.and_then(|error| {
        let values = error.abi_decode_input(values).ok()?;
        let named = error.inputs.iter().zip(&values);
        let named = named.map(|(param, value)| format!("{}: {}", param.name, show(value)));
        let named: Vec<String> = named.collect();
        Some(format!("{}({})", error.name, named.join(", ")))
    });
    Some(known.unwrap_or_else(|| format!("an error with the code 0x{}", hex(selector))))
}

/// Code and interface of a contract, as compilers write them.
struct Compiled {
    code: Vec<u8>,
    abi: Option<JsonAbi>,
}

impl Compiled {
    fn parse(text: &str) -> Result<Self> {
        let text = text.trim();
        if !text.starts_with('{') {
            return Ok(Self {
                code: bytecode(text)?,
                abi: None,
            });
        }
        let json: Value = serde_json::from_str(text).context("this file is not valid JSON")?;
        // Hardhat, then Foundry, then the compiler itself
        let code = [
            &json["bytecode"],
            &json["bytecode"]["object"],
            &json["evm"]["bytecode"]["object"],
        ];
        let code = code.into_iter().find_map(Value::as_str);
        let abi = match &json["abi"] {
            Value::Null => None,
            abi => {
                Some(serde_json::from_value(abi.clone()).context("the ABI in this file is wrong")?)
            }
        };
        Ok(Self {
            code: bytecode(code.context("this file has no bytecode")?)?,
            abi,
        })
    }
}

fn bytecode(text: &str) -> Result<Vec<u8>> {
    let digits = text.strip_prefix("0x").unwrap_or(text);
    ensure!(!digits.is_empty(), "the bytecode is empty");
    // Compilers leave the names of libraries where their addresses belong
    ensure!(
        !digits.contains("__"),
        "this contract uses a library whose address is still missing"
    );
    unhex_vec(digits).context("the bytecode has to be hex")
}

fn address(text: &str) -> Result<Address> {
    parse_address(text).map_err(|error| anyhow!(error.explain()))
}

fn parse_function(text: &str) -> Result<Function> {
    let function = Function::parse(text);
    function.map_err(|_| anyhow!("the function has to look like \"transfer(address,uint256)\""))
}

/// Reads what the user has typed for each parameter.
fn values(params: &[Param], arguments: &[String]) -> Result<Vec<DynSolValue>> {
    if params.len() != arguments.len() {
        bail!(
            "{} arguments are needed, but {} were typed",
            params.len(),
            arguments.len()
        );
    }
    let pairs = params.iter().zip(arguments);
    let values = pairs.map(|(param, text)| {
        let kind = param.resolve()?;
        match kind {
            // Exactly as typed, with all spaces and quotes
            DynSolType::String => Ok(DynSolValue::String(text.clone())),
            kind => kind
                .coerce_str(&translate_addresses(&kind, text))
                .map_err(|_| anyhow!("\"{text}\" is not a {kind}")),
        }
    });
    values.collect()
}

/// Replaces every `kisi…` where the function expects addresses.
fn translate_addresses(kind: &DynSolType, text: &str) -> String {
    if !kind.sol_type_name().contains("address") {
        return text.to_owned();
    }
    let parts = text.split_inclusive(|c: char| !c.is_ascii_alphanumeric());
    let parts = parts.map(|part| {
        let word = part.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        match word.parse::<Address>() {
            Ok(address) => part.replace(word, &hex_address(address)),
            Err(_) => part.to_owned(),
        }
    });
    parts.collect()
}

fn show(value: &DynSolValue) -> String {
    let list = |values: &[DynSolValue]| {
        let values: Vec<String> = values.iter().map(show).collect();
        values.join(", ")
    };
    match value {
        DynSolValue::Bool(value) => value.to_string(),
        DynSolValue::Int(value, _) => value.to_string(),
        DynSolValue::Uint(value, _) => value.to_string(),
        DynSolValue::FixedBytes(word, len) => format!("0x{}", hex(&word[..*len])),
        DynSolValue::Address(address) => Address::from_bytes(address.0.0).to_string(),
        DynSolValue::Function(function) => format!("0x{}", hex(&function[..])),
        DynSolValue::Bytes(bytes) => format!("0x{}", hex(bytes)),
        DynSolValue::String(text) => text.clone(),
        DynSolValue::Array(values) | DynSolValue::FixedArray(values) => {
            format!("[{}]", list(values))
        }
        DynSolValue::Tuple(values) => format!("({})", list(values)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_files_of_every_compiler() {
        let abi = r#"[{"type":"constructor","inputs":[{"name":"a","type":"uint256"}],"stateMutability":"payable"}]"#;
        for text in [
            format!(r#"{{"abi": {abi}, "bytecode": "0x6001"}}"#),
            format!(r#"{{"abi": {abi}, "bytecode": {{"object": "0x6001"}}}}"#),
            format!(r#"{{"abi": {abi}, "evm": {{"bytecode": {{"object": "6001"}}}}}}"#),
        ] {
            let compiled = Compiled::parse(&text).unwrap();
            assert_eq!(compiled.code, [0x60, 1]);
            assert_eq!(compiled.abi.unwrap().constructor.unwrap().inputs.len(), 1);
        }
        assert_eq!(Compiled::parse(" 0x6001\n").unwrap().code, [0x60, 1]);
        for wrong in [
            "",
            "0x",
            "0x6",
            "{}",
            "{",
            r#"{"bytecode": "0x"}"#,
            "0x60__Lib__00",
        ] {
            assert!(Compiled::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn arguments_can_name_addresses_in_both_ways() {
        let owner = Address::from_bytes([0x11; 20]);
        let function =
            parse_function("f(address,address[],(string,address),string,uint8)").unwrap();
        let text = |text: &str| text.to_owned();
        let arguments = [
            owner.to_string(),
            format!("[{owner}, {}]", hex_address(owner)),
            format!("(\"a b\", {owner})"),
            // Not an address, although it looks like one
            owner.to_string(),
            text("7"),
        ];
        let values = values(&function.inputs, &arguments).unwrap();
        let shown: Vec<_> = values.iter().map(show).collect();
        let expected = [
            owner.to_string(),
            format!("[{owner}, {owner}]"),
            format!("(a b, {owner})"),
            owner.to_string(),
            text("7"),
        ];
        assert_eq!(shown, expected);
        assert_eq!(values[3], DynSolValue::String(owner.to_string()));

        let one = parse_function("f(uint8)").unwrap().inputs;
        let amount = parse_function("f(uint256)").unwrap().inputs;
        let amount = super::values(&amount, &[text("1.5 ether")]).unwrap();
        assert_eq!(show(&amount[0]), format!("15{}", "0".repeat(17)));
        for wrong in ["", "256", "-1", "x"] {
            assert!(super::values(&one, &[text(wrong)]).is_err(), "{wrong}");
        }
        assert!(super::values(&one, &[]).is_err());
        assert!(parse_function("transfer").is_err());
    }
}
