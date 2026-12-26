//! Reads tokens that follow ERC-20, the way every wallet does.

use anyhow::Result;
use kisi_core::{
    Address, Amount,
    crypto::Hash,
    evm::{CallError, Log, keccak},
    ledger::Simulation,
};

use crate::{Node, Storage, transfer::read_text};

/// Enough for any honest token. A hostile one must not slow down the wallet.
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

impl<S: Storage> Node<S> {
    /// `None` if there is no token at this address.
    pub fn token(&self, address: Address) -> Result<Option<Token>> {
        let text = |output: Vec<u8>, max| {
            let text = read_text(&output)?;
            let printable = text.chars().filter(|c| !c.is_control());
            let short: String = printable.take(max).collect();
            Some(short.trim().to_owned()).filter(|text| !text.is_empty())
        };
        let Some(symbol) = self.read(address, "symbol()", None)? else {
            return Ok(None);
        };
        let name = self.read(address, "name()", None)?.unwrap_or_default();
        let decimals = self.read(address, "decimals()", None)?;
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

    /// In units. `None` if the contract does not tell.
    pub fn token_balance(&self, token: Address, owner: Address) -> Result<Option<Hash>> {
        let output = self.read(token, "balanceOf(address)", Some(owner))?;
        Ok(output.and_then(|output| output.get(..32)?.try_into().ok()))
    }

    /// What a function returns that takes an address or nothing.
    fn read(
        &self,
        to: Address,
        function: &str,
        argument: Option<Address>,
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
            Ok(outcome) if outcome.receipt.success => Ok(Some(outcome.output)),
            Ok(_) | Err(CallError::Rejected(_)) => Ok(None),
            Err(CallError::Storage(error)) => Err(error),
        }
    }
}
