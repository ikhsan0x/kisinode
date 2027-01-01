use anyhow::Result;
use kisi_core::{
    Action, Address, Amount, Rules, Transaction, TransactionBody,
    crypto::{MlDsa44, OneTimeSignature, SignatureScheme},
    evm::{CallError, Outcome},
    ledger::{Simulation, most_gas, required_gas},
    wallet::Account,
};

use crate::{Node, Storage, token::printable};

/// Encoded size of the body without the action.
const BODY_LEN: usize = 76;

/// What a wallet offers to pay per gas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fee {
    /// Highest price. Only the actual base fee plus the tip is charged.
    pub max: Amount,
    pub tip: Amount,
}

/// A fee that still works if the base fee doubles before the transaction is
/// included. `None` if the base fee is impossibly high.
pub fn suggested_fee(base_fee: Amount) -> Option<Fee> {
    let tip = Amount::from_units(base_fee.units() / 10);
    let max = base_fee.checked_mul(2)?.checked_add(tip)?;
    Some(Fee { max, tip })
}

/// How the sender of a transaction signs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Witness {
    /// With the key of the account, which the ledger does not know yet.
    First,
    /// With the key of the account.
    Known,
    /// With a key of a session.
    Session,
}

impl Witness {
    /// Without a session. `first` tells whether the ledger still lacks the public key
    /// of the sender.
    pub fn of_account(first: bool) -> Self {
        if first { Self::First } else { Self::Known }
    }
}

/// Encoded size of a transaction, which decides most of its gas.
pub fn transaction_len(action: &Action, witness: Witness) -> usize {
    // One byte names each kind of key and signature
    const SIGNATURE: usize = 1 + MlDsa44::SIGNATURE_LEN;
    const IN_SESSION: usize = 1 + OneTimeSignature::LEN;
    let own = match witness {
        Witness::First => 1 + MlDsa44::PUBLIC_KEY_LEN + SIGNATURE,
        Witness::Known => SIGNATURE,
        Witness::Session => IN_SESSION,
    };
    let sponsor = match action.sponsor() {
        Some(_) => SIGNATURE,
        None => 0,
    };
    let action = borsh::object_length(action).expect("actions are short");
    // One byte says whether there is a key
    BODY_LEN + action + 1 + own + sponsor
}

/// Gas that a transfer uses to an address that was used before and has no contract.
pub fn transfer_gas(rules: &Rules, first: bool) -> u64 {
    let action = Action::Call {
        to: Address::from_bytes([0; Address::LEN]),
        value: Amount::ZERO,
        input: Vec::new(),
    };
    let len = transaction_len(&action, Witness::of_account(first));
    required_gas(rules, &action, len)
}

impl<S: Storage> Node<S> {
    /// Gas that a transaction needs at the moment, or what happens if it fails
    /// anyway.
    pub fn gas_for(
        &self,
        sender: Address,
        action: &Action,
        witness: Witness,
    ) -> Result<Result<u64, Outcome>, CallError> {
        let encoded_len = transaction_len(action, witness);
        let runs_code = self.has_contracts()
            && (self.ledger().runs_code(action)).map_err(CallError::Storage)?;
        if !runs_code {
            let plain = self.plain_gas(sender, action, witness);
            return Ok(Ok(plain.map_err(CallError::Storage)?));
        }
        let (to, value, input) = match action {
            Action::Call { to, value, input } => (Some(*to), *value, input.clone()),
            Action::Create { value, init_code } => (None, *value, init_code.clone()),
            _ => (Some(sender), Amount::ZERO, Vec::new()),
        };
        self.estimate_gas(&Simulation {
            sender,
            to,
            value,
            input,
            steps: action.steps().map(Vec::from).unwrap_or_default(),
            gas_limit: most_gas(self.spec(), self.next_slot()),
            encoded_len,
        })
    }

    /// Gas of a transaction that runs no contract, which is known exactly.
    fn plain_gas(&self, sender: Address, action: &Action, witness: Witness) -> Result<u64> {
        let rules = self.spec().rules_at(self.next_slot());
        let gas = required_gas(rules, action, transaction_len(action, witness));
        Ok(if self.is_extended() {
            gas + self.ledger().new_account_gas(sender, action)?
        } else {
            gas
        })
    }

    /// The same as [`Node::gas_for`], with 20% more for a contract. Other
    /// transactions may change what it does before this one has its turn. What is
    /// left over costs nothing.
    pub fn gas_limit_for(
        &self,
        sender: Address,
        action: &Action,
        witness: Witness,
    ) -> Result<Result<u64, Outcome>, CallError> {
        let plain = self.plain_gas(sender, action, witness);
        let plain = plain.map_err(CallError::Storage)?;
        let most = most_gas(self.spec(), self.next_slot());
        let gas = self.gas_for(sender, action, witness)?;
        Ok(gas.map(|gas| match gas {
            gas if gas == plain => gas,
            gas => (gas + gas / 5).min(most),
        }))
    }
}

/// The place of a transaction in the ledger.
#[derive(Clone, Copy, Debug)]
pub struct Position {
    pub chain_id: u64,
    pub nonce: u64,
    /// See [`transfer_gas`].
    pub first: bool,
}

/// Signs a transfer from `account`. `randomness` must never be used twice.
pub fn transfer(
    account: &Account,
    position: Position,
    gas_limit: u64,
    (to, value): (Address, Amount),
    fee: Fee,
    randomness: &[u8; 32],
) -> Transaction {
    let action = Action::Call {
        to,
        value,
        input: Vec::new(),
    };
    sign(account, position, action, gas_limit, fee, randomness)
}

/// Signs any transaction from `account`. `randomness` must never be used twice.
pub fn sign(
    account: &Account,
    position: Position,
    action: Action,
    gas_limit: u64,
    fee: Fee,
    randomness: &[u8; 32],
) -> Transaction {
    let body = TransactionBody {
        chain_id: position.chain_id,
        nonce: position.nonce,
        sender: account.address(),
        gas_limit,
        max_fee_per_gas: fee.max,
        max_tip_per_gas: fee.tip,
        action,
    };
    account.sign(body, position.first, randomness)
}

/// Long enough for any honest reason. A contract can claim anything.
const MAX_REASON: usize = 300;

/// Why a contract refused a call, if it says so in one of the two ways that are
/// built into Solidity: `Error(string)` and `Panic(uint256)`.
pub fn revert_reason(output: &[u8]) -> Option<String> {
    let (selector, data) = output.split_first_chunk::<4>()?;
    match selector {
        [0x08, 0xc3, 0x79, 0xa0] => Some(printable(&read_text(data)?, MAX_REASON)),
        [0x4e, 0x48, 0x7b, 0x71] => Some(format!("Panic(0x{:02x})", read_number(data, 0)?)),
        _ => None,
    }
}

/// A single text, as Solidity encodes it. The end may be missing.
pub(crate) fn read_text(data: &[u8]) -> Option<String> {
    let start = usize::try_from(read_number(data, 0)?).ok()?;
    let len = usize::try_from(read_number(data, start)?).ok()?;
    let text = data.get(start.checked_add(32)?..)?;
    Some(String::from_utf8_lossy(&text[..len.min(text.len())]).into_owned())
}

/// A word of 32 bytes, if it is a number of normal size.
fn read_number(data: &[u8], at: usize) -> Option<u64> {
    let word = data.get(at..at.checked_add(32)?)?;
    let (zeros, number) = word.split_last_chunk::<8>()?;
    let is_small = zeros.iter().all(|byte| *byte == 0);
    is_small.then(|| u64::from_be_bytes(*number))
}

#[cfg(test)]
mod tests {
    use kisi_core::{evm::keccak, ledger::intrinsic_gas, wallet::SeedPhrase};

    use super::*;

    #[test]
    fn a_transfer_has_exactly_the_gas_it_needs() {
        let account = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 0);
        let rules = Rules::default();
        let fee = suggested_fee(rules.min_base_fee).unwrap();
        for first in [true, false] {
            let position = Position {
                chain_id: 1,
                nonce: 0,
                first,
            };
            let value = (account.address(), Amount::ONE_KISI);
            let gas = transfer_gas(&rules, first);
            let tx = transfer(&account, position, gas, value, fee, &[0; 32]);
            let needed = intrinsic_gas(&rules, tx.encode().len());
            assert_eq!(tx.body.gas_limit, needed);
        }
    }

    #[test]
    fn the_length_is_known_before_signing() {
        let account = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 0);
        let fee = suggested_fee(Amount::from_units(1)).unwrap();
        let (to, value) = (account.address(), Amount::ONE_KISI);
        for first in [true, false] {
            for len in [0, 1, 300] {
                let bytes = vec![1; len];
                let actions = [
                    Action::Call {
                        to,
                        value,
                        input: bytes.clone(),
                    },
                    Action::Create {
                        value,
                        init_code: bytes,
                    },
                    Action::RotateKey {
                        new_key: account.public_key(),
                    },
                ];
                for action in actions {
                    let position = Position {
                        chain_id: 1,
                        nonce: 0,
                        first,
                    };
                    let expected = transaction_len(&action, Witness::of_account(first));
                    let tx = sign(&account, position, action, 0, fee, &[0; 32]);
                    assert_eq!(tx.encode().len(), expected);
                }
            }
        }
    }

    #[test]
    fn reads_the_reasons_of_solidity() {
        let word = |number: u8| {
            let mut word = [0; 32];
            word[31] = number;
            word
        };
        let selector = |name: &str| keccak(name.as_bytes())[..4].to_vec();
        let mut text = [0; 32];
        text[..5].copy_from_slice(b"mahal");
        let error = selector("Error(string)");
        let error = [&error[..], &word(32), &word(5), &text].concat();
        assert_eq!(revert_reason(&error).as_deref(), Some("mahal"));
        let panic = [&selector("Panic(uint256)")[..], &word(0x11)].concat();
        assert_eq!(revert_reason(&panic).as_deref(), Some("Panic(0x11)"));
        // Contracts can return anything
        for len in 0..error.len() {
            revert_reason(&error[..len]);
        }
        let hostile = [&error[..4], &[0xff; 96]].concat();
        assert_eq!(revert_reason(&hostile), None);
        let hostile = [&error[..4], &word(32), &[0; 24], &[0xff; 8], &text].concat();
        // Without the zeros behind the text
        assert_eq!(revert_reason(&hostile).as_deref(), Some("mahal"));
        assert_eq!(revert_reason(&[1, 2, 3, 4]), None);
    }
}
