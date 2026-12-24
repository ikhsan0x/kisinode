use kisi_core::{
    Action, Address, Amount, Rules, Transaction, TransactionBody, ledger::intrinsic_gas,
    wallet::Account,
};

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

/// Signs a transfer from `account`, with exactly as much gas as it needs.
///
/// `first` tells whether the ledger still lacks the public key of the account.
/// Signs twice, so `randomness` holds two independent values.
#[expect(
    clippy::too_many_arguments,
    reason = "every value is a separate decision of the caller"
)]
pub fn transfer(
    account: &Account,
    chain_id: u64,
    rules: &Rules,
    nonce: u64,
    first: bool,
    (to, value): (Address, Amount),
    fee: Fee,
    randomness: &[[u8; 32]; 2],
) -> Transaction {
    let sign = |gas_limit, randomness| {
        let body = TransactionBody {
            chain_id,
            nonce,
            sender: account.address(),
            gas_limit,
            max_fee_per_gas: fee.max,
            max_tip_per_gas: fee.tip,
            action: Action::Call {
                to,
                value,
                input: Vec::new(),
            },
        };
        account.sign(body, first, randomness)
    };
    // The size does not depend on the gas limit, so a first try reveals it
    let gas = intrinsic_gas(rules, sign(0, &randomness[0]).encode().len());
    sign(gas, &randomness[1])
}
