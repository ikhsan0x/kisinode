use crate::{
    Amount,
    block::Header,
    genesis::{ChainSpec, Rules},
};

/// Gas of the cheapest possible transaction, apart from its bytes.
const BASE_GAS: u64 = 21_000;

/// The base fee changes by at most 1/8 per slot, as in EIP-1559.
const MAX_CHANGE: u128 = 8;

/// Gas that a transaction costs before it does anything. Its bytes dominate,
/// because the size of a block is what limits this network.
pub fn intrinsic_gas(rules: &Rules, encoded_len: usize) -> u64 {
    BASE_GAS.saturating_add(rules.gas_per_byte.saturating_mul(encoded_len as u64))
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
