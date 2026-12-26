//! Reads what clients send.

use std::collections::BTreeMap;

use kisi_chain::{Storage, Witness, unhex_vec};
use kisi_core::{
    Action, Address, Amount, MAX_STEPS, Step,
    block::Header,
    crypto::Hash,
    ledger::{BlockOverride, Override, Simulation, most_gas},
};
use serde_json::Value;

use super::{INVALID_PARAMS, RpcError, SERVER_ERROR};
use crate::{Node, Store};

/// Accounts or slots that one request can change for itself.
const MAX_OVERRIDES: usize = 1_000;

/// The parameters of a request, as a list.
pub struct Params<'a>(pub &'a Value);

impl Params<'_> {
    pub fn wrong(&self, index: usize, expected: &str) -> RpcError {
        let message = format!("invalid argument {index}: expected {expected}");
        RpcError::new(INVALID_PARAMS, message)
    }

    pub fn address(&self, index: usize) -> Result<Address, RpcError> {
        parse_address(&self.0[index]).ok_or_else(|| self.wrong(index, "an address"))
    }

    pub fn hash(&self, index: usize) -> Result<Hash, RpcError> {
        parse_hash(&self.0[index]).ok_or_else(|| self.wrong(index, "a hash"))
    }

    /// `None` if there is no such block.
    pub fn block(&self, node: &Node, index: usize) -> Result<Option<Header>, RpcError> {
        find_block(node, &self.0[index])
    }

    pub fn known_block(&self, node: &Node, index: usize) -> Result<Header, RpcError> {
        let header = self.block(node, index)?;
        header.ok_or_else(|| RpcError::new(SERVER_ERROR, "unknown block"))
    }

    pub fn at(&self, node: &Node, height: u64) -> Result<Header, RpcError> {
        let header = node.store().header(height)?;
        header.ok_or_else(|| RpcError::new(SERVER_ERROR, "unknown block"))
    }

    /// A block whose state is still there.
    pub fn state(&self, node: &Node, index: usize) -> Result<Header, RpcError> {
        let header = self.known_block(node, index)?;
        if node.tip().height - header.height > Store::KEPT_STATES {
            let message = format!(
                "the state is only available for the newest {} blocks",
                Store::KEPT_STATES
            );
            return Err(RpcError::new(SERVER_ERROR, message));
        }
        Ok(header)
    }

    /// What the state should be instead, for a while.
    pub fn overrides(&self, index: usize) -> Result<Vec<(Address, Override)>, RpcError> {
        parse_overrides(&self.0[index])
            .ok_or_else(|| self.wrong(index, "accounts and what they should have"))
    }

    /// The same as a named part of an object.
    pub fn overrides_in(&self, name: &str) -> Result<Vec<(Address, Override)>, RpcError> {
        parse_overrides(&self.0[name]).ok_or_else(|| wrong_part(name))
    }

    pub fn block_override_in(&self, name: &str) -> Result<BlockOverride, RpcError> {
        parse_block_override(&self.0[name]).ok_or_else(|| wrong_part(name))
    }

    pub fn quantity(&self, index: usize) -> Result<u64, RpcError> {
        parse_quantity(&self.0[index]).ok_or_else(|| self.wrong(index, "a number"))
    }

    pub fn block_override(&self, index: usize) -> Result<BlockOverride, RpcError> {
        parse_block_override(&self.0[index]).ok_or_else(|| self.wrong(index, "changes of a block"))
    }

    /// Sender and action of a call that looks like a transaction.
    pub fn action(&self, index: usize) -> Result<(Address, Action), RpcError> {
        read_action(&self.0[index]).map_err(|expected| self.wrong(index, expected))
    }

    /// How the sender would sign. `session: true` in the request means with a key of a
    /// session.
    pub fn witness(&self, index: usize, first: bool) -> Witness {
        match self.0[index]["session"].as_bool() {
            Some(true) => Witness::Session,
            _ => Witness::of_account(first),
        }
    }

    pub fn simulation(&self, node: &Node, index: usize) -> Result<Simulation, RpcError> {
        read_simulation(node, &self.0[index]).map_err(|expected| self.wrong(index, expected))
    }
}

fn wrong_part(name: &str) -> RpcError {
    RpcError::new(INVALID_PARAMS, format!("invalid {name}"))
}

/// One of several calls, with the names that wallets use for them (EIP-5792).
pub fn parse_step(call: &Value) -> Option<Step> {
    let optional = |name: &str| Some(&call[name]).filter(|value| !value.is_null());
    Some(Step {
        to: parse_address(optional("to")?)?,
        value: optional("value").map_or(Some(Amount::ZERO), parse_amount)?,
        input: optional("data")
            .or(optional("input"))
            .map_or(Some(Vec::new()), parse_bytes)?,
    })
}

/// A number, a name like `latest`, a hash, or an object with a number or a hash.
pub fn find_block(node: &Node, block: &Value) -> Result<Option<Header>, RpcError> {
    let block = match block {
        Value::Object(fields) => (fields.get("blockHash"))
            .or(fields.get("blockNumber"))
            .unwrap_or(&Value::Null),
        block => block,
    };
    let height = match block.as_str() {
        // Every block is final at once, so all of these are the same
        None if block.is_null() => return Ok(Some(node.tip().clone())),
        Some("latest" | "pending" | "safe" | "finalized") => return Ok(Some(node.tip().clone())),
        Some("earliest") => Some(0),
        _ => match parse_hash(block) {
            Some(hash) => node.store().height_of(&hash)?,
            None => {
                let wrong = || RpcError::new(INVALID_PARAMS, "expected the number of a block");
                Some(parse_quantity(block).ok_or_else(wrong)?)
            }
        },
    };
    // Of the block with which a snapshot starts, there is only the header
    let first = node.store().first_block()?;
    let known = |height: &u64| *height == 0 || (first..=node.tip().height).contains(height);
    match height.filter(known) {
        Some(height) => Ok(node.store().header(height)?),
        None => Ok(None),
    }
}

/// Hexadecimal text without unnecessary zeros, although nobody minds them. Also
/// takes plain numbers, which some people type by hand.
pub fn parse_number(value: &Value) -> Option<u128> {
    match value {
        Value::Number(number) => number.as_u64().map(u128::from),
        Value::String(text) => {
            let digits = text.strip_prefix("0x")?;
            // The parser of the standard library would accept a sign
            let valid = digits.bytes().all(|byte| byte.is_ascii_hexdigit());
            valid.then(|| u128::from_str_radix(digits, 16).ok())?
        }
        _ => None,
    }
}

pub fn parse_quantity(value: &Value) -> Option<u64> {
    parse_number(value)?.try_into().ok()
}

pub fn parse_amount(value: &Value) -> Option<Amount> {
    parse_number(value).map(Amount::from_units)
}

pub fn parse_bytes(value: &Value) -> Option<Vec<u8>> {
    unhex_vec(value.as_str()?.strip_prefix("0x")?)
}

pub fn parse_hash(value: &Value) -> Option<Hash> {
    parse_bytes(value)?.try_into().ok()
}

/// A slot, which some tools shorten like a number.
pub fn parse_word(value: &Value) -> Option<Hash> {
    let digits = value.as_str()?.strip_prefix("0x")?;
    unhex_vec(&format!("{digits:0>64}"))?.try_into().ok()
}

/// Takes both ways to write an address.
pub fn parse_address(value: &Value) -> Option<Address> {
    let text = value.as_str()?;
    kisi_chain::parse_address(text).ok()
}

/// Sender and action of a call that looks like a transaction. Fails with what was
/// expected instead.
pub fn read_action(value: &Value) -> Result<(Address, Action), &'static str> {
    let request = value;
    let optional = |name: &str| Some(&request[name]).filter(|value| !value.is_null());
    let sponsor = optional("sponsor");
    let from = match optional("from") {
        Some(from) => parse_address(from).ok_or("a sender")?,
        None => Address::from_bytes([0; Address::LEN]),
    };
    // Ethereum has no words for stakes, so they come in the encoding of this
    // network
    if let Some(action) = optional("action") {
        let action = parse_bytes(action).and_then(|bytes| borsh::from_slice(&bytes).ok());
        return Ok((from, action.ok_or("an action")?));
    }
    if let Some(calls) = optional("calls") {
        let calls = calls.as_array().filter(|calls| calls.len() <= MAX_STEPS);
        let steps = calls.and_then(|calls| calls.iter().map(parse_step).collect());
        let steps = steps.ok_or("1 to 16 calls")?;
        let action = match sponsor {
            Some(sponsor) => Action::Sponsored {
                sponsor: parse_address(sponsor).ok_or("a sponsor")?,
                steps,
            },
            None => Action::Batch { steps },
        };
        return Ok((from, action));
    }
    let value = match optional("value") {
        Some(value) => parse_amount(value).ok_or("a value")?,
        None => Amount::ZERO,
    };
    let input = match optional("input").or(optional("data")) {
        Some(input) => parse_bytes(input).ok_or("an input")?,
        None => Vec::new(),
    };
    let action = match optional("to") {
        Some(to) => {
            let to = parse_address(to).ok_or("a recipient")?;
            Action::Call { to, value, input }
        }
        None => Action::Create {
            value,
            init_code: input,
        },
    };
    Ok((from, action))
}

/// A call that is only tried out.
pub fn read_simulation(node: &Node, value: &Value) -> Result<Simulation, &'static str> {
    let (sender, action) = read_action(value)?;
    let gas = parse_quantity(&value["gas"]);
    let mut steps = Vec::new();
    let (to, value, input) = match action {
        Action::Create { value, init_code } => (None, value, init_code),
        Action::Call { to, value, input } => (Some(to), value, input),
        Action::Batch { steps: all } | Action::Sponsored { steps: all, .. } => {
            steps = all;
            (Some(sender), Amount::ZERO, Vec::new())
        }
        Action::RotateKey { .. } | Action::Stake(_) | Action::Session(_) => {
            return Err("a call");
        }
    };
    let limit = most_gas(node.spec(), node.next_slot());
    Ok(Simulation {
        sender,
        to,
        value,
        input,
        steps,
        gas_limit: gas.unwrap_or(limit).min(limit),
        encoded_len: 0,
    })
}

fn parse_overrides(value: &Value) -> Option<Vec<(Address, Override)>> {
    let accounts = match value {
        Value::Null => return Some(Vec::new()),
        Value::Object(accounts) if accounts.len() <= MAX_OVERRIDES => accounts,
        _ => return None,
    };
    let slots = |value: &Value| -> Option<BTreeMap<Hash, Hash>> {
        let slots = value.as_object().filter(|s| s.len() <= MAX_OVERRIDES)?;
        let slots = slots.iter().map(|(slot, value)| {
            let slot = parse_word(&Value::String(slot.clone()))?;
            Some((slot, parse_word(value)?))
        });
        slots.collect()
    };
    let one = |(address, change): (&String, &Value)| {
        let optional = |name: &str| Some(&change[name]).filter(|value| !value.is_null());
        // One replaces all slots, and the other only some of them
        let (state, diff) = (optional("state"), optional("stateDiff"));
        if state.is_some() && diff.is_some() {
            return None;
        }
        let storage = state.or(diff).map(slots);
        let change = Override {
            balance: match optional("balance") {
                Some(value) => Some(parse_riches(value)?),
                None => None,
            },
            nonce: match optional("nonce") {
                Some(value) => Some(parse_quantity(value)?),
                None => None,
            },
            code: match optional("code") {
                Some(value) => Some(parse_bytes(value)?),
                None => None,
            },
            is_empty: state.is_some(),
            storage: match storage {
                Some(slots) => slots?,
                None => BTreeMap::new(),
            },
        };
        Some((kisi_chain::parse_address(address).ok()?, change))
    };
    accounts.iter().map(one).collect()
}

/// Tools like to give somebody all the money that Ethereum could write down. More than
/// that must still fit on top of it here.
fn parse_riches(value: &Value) -> Option<Amount> {
    const MOST: u128 = u128::MAX / 4;
    let word = parse_word(value)?;
    let (high, low) = word.split_at(16);
    let low = u128::from_be_bytes(low.try_into().ok()?);
    let is_large = high.iter().any(|byte| *byte != 0);
    Some(Amount::from_units(if is_large {
        MOST
    } else {
        low.min(MOST)
    }))
}

fn parse_block_override(value: &Value) -> Option<BlockOverride> {
    // Tools use the old names and the new ones
    let find = |names: [&str; 2]| {
        let found = names.iter().map(|name| &value[*name]);
        found.into_iter().find(|value| !value.is_null())
    };
    fn read<T>(value: Option<&Value>, parse: impl Fn(&Value) -> Option<T>) -> Option<Option<T>> {
        value.map_or(Some(None), |value| parse(value).map(Some))
    }
    Some(BlockOverride {
        height: read(find(["number", "blockNumber"]), parse_quantity)?,
        time: read(find(["time", "timestamp"]), parse_quantity)?,
        proposer: read(find(["feeRecipient", "coinbase"]), parse_address)?,
        gas_limit: read(find(["gasLimit", "blockGasLimit"]), parse_quantity)?,
        base_fee: read(find(["baseFeePerGas", "baseFee"]), parse_amount)?,
        random: read(find(["prevRandao", "random"]), parse_word)?,
    })
}
