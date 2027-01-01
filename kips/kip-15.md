---
kip: 15
title: No call makes KISI
kind: Chain
status: Review
created: 2027-01-01
---

## Summary

After every call of a contract, each node counts the KISI of all accounts that the call has touched. If there are more than before, the call fails as a whole. Nothing is known that could cause this. It is a second lock, in case that there is a mistake behind the first one.

## Reason

On several other chains, the rules were right, but a mistake in the program made coins out of nothing: on Optimism in 2022, on Saga and several Cosmos chains in 2026, and on ApeChain in December 2026, where one coin became 268 million within a single transaction. Each time, something was not undone together with the rest of a failed call. The checks at the end of a block did not notice, because they used the same wrong numbers.

Kisinode uses `revm` without changing how it undoes things, and a random search has found no such mistake ([tests](#tests)). But `revm` is updated now and then, and our own code around it changes too.

## Rules

This holds for every call that the EVM runs: a transaction with one call, each step of a batch, and the calls that a block makes by itself ([KIP-10](kip-10.md)).

1. `before` is the sum of the balances, as they were before the call, of all accounts that the call has changed. In a batch, the sender has the money there that it was lent for the gas of this step.
2. `after` is the sum of the balances of the same accounts afterwards, plus the fee, which the sender has paid already and nobody has received yet.
3. If `after` is larger than `before`, the call fails: it changes nothing, has no output and no events, and uses up its whole gas limit. The sender pays for that, and its number goes up by one, as for every other failed transaction.

Both sums have 256 bits, so they cannot overflow. `after` may be smaller, because a contract can destroy KISI with `SELFDESTRUCT`.

## Decisions

- **Fail instead of stopping the chain.** A node that stops would be safe too, but then whoever finds such a mistake could stop all nodes at once.
- **After every call, not after every block.** The accounts are still known there, so the check costs almost nothing. It also hits only the transaction that is to blame.
- **From the balances, not from a counter.** A counter that is undone together with the mistake would tell nothing.

## Effect on what exists

None. Every block of the public network has the same result with this check. Transactions that it could stop have never existed, so there is no slot from which on it holds: nodes with and without it agree about every block, as long as there is no such mistake. That is the only reason to leave out the entry in `upgrades` which [KIP-1](kip-1.md) asks for.

## Security

If such a mistake exists and somebody uses it, nodes without this check would accept a block that the others refuse. Then the chain goes on with the rule of those who have more than 2/3 of the stake, and waits if neither side has. So all validators should have it.

It only counts KISI. Tokens are the business of their contracts, and stakes have a counting of their own ([STAKING.md](../docs/STAKING.md)).

## Tests

- `core/src/evm/mod.rs`: a ledger that gives the EVM one unit too much. Without the check, the call succeeds.
- `core/tests/chaos.rs`: thousands of random programs that create, pay, call, destroy and undo inside of each other. None leaves more KISI than before, and a failed one leaves nothing else either.
- `core/tests/money.rs`: counts all KISI after every block, over all kinds of transactions.
