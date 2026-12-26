use crate::{
    Action, Amount,
    block::Header,
    evm::STATE_BYTE_GAS,
    genesis::{ChainSpec, Rules},
    session::SessionAction,
};

/// Gas of the cheapest possible transaction, apart from its bytes.
const BASE_GAS: u64 = 21_000;
const CREATE_GAS: u64 = 32_000;
const INIT_CODE_WORD_GAS: u64 = 2;
/// Every step of a batch. As much as sending KISI from one contract to another.
pub(super) const STEP_GAS: u64 = 9_000;
/// Room that a session takes in the state besides its targets.
const SESSION_LEN: usize = 220;

/// The base fee changes by at most 1/8 per slot, as in EIP-1559.
const MAX_CHANGE: u128 = 8;

/// Gas that a transaction costs before it does anything. Its bytes dominate,
/// because the size of a block is what limits this network.
pub fn intrinsic_gas(rules: &Rules, encoded_len: usize) -> u64 {
    BASE_GAS.saturating_add(rules.gas_per_byte.saturating_mul(encoded_len as u64))
}

/// Gas that this transaction needs at least. Creating a contract costs more, as
/// on Ethereum (EIP-2 and EIP-3860).
pub fn required_gas(rules: &Rules, action: &Action, encoded_len: usize) -> u64 {
    let init_code_len = match action {
        Action::Create { init_code, .. } => Some(init_code.len()),
        _ => None,
    };
    let gas = required_gas_for(rules, init_code_len, encoded_len);
    gas.saturating_add(match action {
        Action::Batch { steps } | Action::Sponsored { steps, .. } => STEP_GAS * steps.len() as u64,
        Action::Session(SessionAction::Open { targets, .. }) => {
            let len = borsh::object_length(targets).unwrap_or(usize::MAX);
            STATE_BYTE_GAS.saturating_mul((SESSION_LEN + len) as u64)
        }
        _ => 0,
    })
}

/// The same for a transaction that does not exist yet. The length of the code is
/// `None` if it does not create a contract.
pub(super) fn required_gas_for(
    rules: &Rules,
    init_code_len: Option<usize>,
    encoded_len: usize,
) -> u64 {
    let gas = intrinsic_gas(rules, encoded_len);
    init_code_len.map_or(gas, |len| {
        let words = len.div_ceil(32) as u64;
        gas.saturating_add(CREATE_GAS + INIT_CODE_WORD_GAS * words)
    })
}

/// Shares of the community pool and the proposer in the fees of one block.
pub fn split_fees(rules: &Rules, fees: Amount) -> Option<(Amount, Amount)> {
    let percent = u64::from(rules.community_percent);
    let community = Amount::from_units(fees.checked_mul(percent)?.units() / 100);
    Some((community, fees.checked_sub(community)?))
}

/// Base fee of a block in `slot` on top of `parent`.
pub fn next_base_fee(spec: &ChainSpec, parent: &Header, slot: u64) -> Amount {
    let rules = spec.rules_at(slot);
    let mut fee = adjust(rules, parent.base_fee, parent.gas_used);
    // Skipped slots count as empty blocks. Otherwise a fee that nobody is willing
    // to pay would never fall again: no transactions, no blocks, no change
    for _ in parent.slot.saturating_add(1)..slot {
        let next = adjust(rules, fee, 0);
        // Stops after a few hundred rounds at most, however far away `slot` is
        if next == fee {
            break;
        }
        fee = next;
    }
    fee
}

fn adjust(rules: &Rules, fee: Amount, gas_used: u64) -> Amount {
    let target = u128::from(rules.gas_target);
    let used = u128::from(gas_used);
    let units = fee.units();
    // ChainSpec::new bounds the rules, and nobody could pay fees anywhere near
    // the point where this saturates
    let change = |distance: u128| units.saturating_mul(distance) / target / MAX_CHANGE;
    let next = if used > target {
        // At least one unit, or a very low fee could never rise
        units.saturating_add(change(used - target).max(1))
    } else {
        units.saturating_sub(change(target - used))
    };
    Amount::from_units(next).max(rules.min_base_fee)
}
