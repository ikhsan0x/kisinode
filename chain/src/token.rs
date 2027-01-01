//! Reads tokens that follow ERC-20, the way every wallet does.

use anyhow::Result;
use kisi_core::{
    Address, Amount,
    crypto::Hash,
    evm::{CallError, Log, keccak},
    ledger::Simulation,
};

use crate::{Node, Storage, transfer::read_text};

/// Enough for any honest token. A hostile one must not slow down the wallet. So whoever
/// asks many of them has to add up what these functions say about the gas that they took.
pub const TOKEN_GAS: u64 = 3 * READ_GAS;
const READ_GAS: u64 = 500_000;
/// Longer texts are cut off, since a contract can claim anything.
const MAX_NAME: usize = 40;
const MAX_SYMBOL: usize = 12;

/// Keccak-256 of `Transfer(address,address,uint256)`, with which a token announces a
/// payment.
pub const TRANSFER_TOPIC: Hash = [
    0xdd, 0xf2, 0x52, 0xad, 0x1b, 0xe2, 0xc8, 0x9b, 0x69, 0xc2, 0xb0, 0x68, 0xfc, 0x37, 0x8d, 0xaa,
    0x95, 0x2b, 0xa7, 0xf1, 0x63, 0xc4, 0xa1, 0x16, 0x28, 0xf5, 0x5a, 0x4d, 0xf5, 0x23, 0xb3, 0xef,
];

/// How a token describes itself. Nobody checks whether that is true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub name: String,
    pub symbol: String,
    /// One token has 10 to the power of this many units.
    pub decimals: u8,
}

/// A payment that a token has announced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenTransfer {
    pub token: Address,
    pub from: Address,
    pub to: Address,
    pub units: Hash,
}

impl TokenTransfer {
    /// `None` if the log means something else.
    pub fn read(log: &Log) -> Option<Self> {
        let [event, from, to] = log.topics[..] else {
            return None;
        };
        if event != TRANSFER_TOPIC {
            return None;
        }
        Some(Self {
            token: log.address,
            from: address_in(&from)?,
            to: address_in(&to)?,
            units: log.data[..].try_into().ok()?,
        })
    }
}

/// The address that a word of 32 bytes holds.
pub(crate) fn address_in(word: &Hash) -> Option<Address> {
    let (zeros, address) = word.split_last_chunk::<20>()?;
    let is_address = zeros.iter().all(|byte| *byte == 0);
    is_address.then(|| Address::from_bytes(*address))
}

/// A text that a stranger has chosen, on one line and at most `max` characters long. Leaves
/// out characters that nobody sees, or that change the direction in which others are read.
/// With those, a name could look like another one or hide what stands next to it.
pub fn printable(text: &str, max: usize) -> String {
    let visible = text
        .chars()
        .filter(|c| !c.is_control() && !is_invisible(*c));
    let short: String = visible.take(max).collect();
    short.trim().to_owned()
}

fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

impl<S: Storage> Node<S> {
    /// `None` if there is no token at this address. Also tells how much gas that took, at
    /// most [`TOKEN_GAS`].
    pub fn token(&self, address: Address) -> Result<(Option<Token>, u64)> {
        let mut gas = 0;
        let token = self.read_token(address, &mut gas)?;
        Ok((token, gas))
    }

    fn read_token(&self, address: Address, gas: &mut u64) -> Result<Option<Token>> {
        let text = |output: Vec<u8>, max| {
            let text = printable(&read_text(&output)?, max);
            Some(text).filter(|text| !text.is_empty())
        };
        let Some(symbol) = self.read(address, "symbol()", None, gas)? else {
            return Ok(None);
        };
        let name = self.read(address, "name()", None, gas)?.unwrap_or_default();
        let decimals = self.read(address, "decimals()", None, gas)?;
        let decimals = decimals.and_then(|output| {
            let (last, zeros) = output.get(..32)?.split_last()?;
            zeros.iter().all(|byte| *byte == 0).then_some(*last)
        });
        let (Some(symbol), Some(decimals)) = (text(symbol, MAX_SYMBOL), decimals) else {
            return Ok(None);
        };
        Ok(Some(Token {
            name: text(name, MAX_NAME).unwrap_or_else(|| symbol.clone()),
            symbol,
            decimals,
        }))
    }

    /// In units, and how much gas that took. `None` if the contract does not tell.
    pub fn token_balance(&self, token: Address, owner: Address) -> Result<(Option<Hash>, u64)> {
        let mut gas = 0;
        let output = self.read(token, "balanceOf(address)", Some(owner), &mut gas)?;
        let units = output.and_then(|output| output.get(..32)?.try_into().ok());
        Ok((units, gas))
    }

    /// What a function returns that takes an address or nothing. Adds its gas to `gas`.
    fn read(
        &self,
        to: Address,
        function: &str,
        argument: Option<Address>,
        gas: &mut u64,
    ) -> Result<Option<Vec<u8>>> {
        let mut input = keccak(function.as_bytes())[..4].to_vec();
        if let Some(address) = argument {
            input.extend([0; 12]);
            input.extend(address.as_bytes());
        }
        let call = Simulation {
            sender: Address::from_bytes([0; Address::LEN]),
            to: Some(to),
            value: Amount::ZERO,
            input,
            steps: Vec::new(),
            gas_limit: READ_GAS,
            encoded_len: 0,
        };
        match self.simulate(&call) {
            Ok(outcome) => {
                *gas += outcome.receipt.gas_used;
                Ok(outcome.receipt.success.then_some(outcome.output))
            }
            Err(CallError::Rejected(_)) => Ok(None),
            Err(CallError::Storage(error)) => Err(error),
        }
    }
}
