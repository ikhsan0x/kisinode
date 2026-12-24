use kisi_core::{
    Action, Address, Amount, Rules, Transaction, TransactionBody,
    crypto::{MlDsa44, SignatureScheme},
    ledger::intrinsic_gas,
    wallet::Account,
};

/// Encoded size of a transfer without key and signature.
const BODY_LEN: usize = 117;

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

/// Gas that a transfer uses. `first` tells whether the ledger still lacks the
/// public key of the sender, which makes the transaction larger.
pub fn transfer_gas(rules: &Rules, first: bool) -> u64 {
    // One byte says whether there is a key, and one the kind of each
    let key = if first {
        1 + MlDsa44::PUBLIC_KEY_LEN
    } else {
        0
    };
    intrinsic_gas(rules, BODY_LEN + 1 + key + 1 + MlDsa44::SIGNATURE_LEN)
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
    rules: &Rules,
    (to, value): (Address, Amount),
    fee: Fee,
    randomness: &[u8; 32],
) -> Transaction {
    let body = TransactionBody {
        chain_id: position.chain_id,
        nonce: position.nonce,
        sender: account.address(),
        gas_limit: transfer_gas(rules, position.first),
        max_fee_per_gas: fee.max,
        max_tip_per_gas: fee.tip,
        action: Action::Call {
            to,
            value,
            input: Vec::new(),
        },
    };
    account.sign(body, position.first, randomness)
}

#[cfg(test)]
mod tests {
    use kisi_core::wallet::SeedPhrase;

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
            let tx = transfer(&account, position, &rules, value, fee, &[0; 32]);
            let needed = intrinsic_gas(&rules, tx.encode().len());
            assert_eq!(tx.body.gas_limit, needed);
        }
    }
}
