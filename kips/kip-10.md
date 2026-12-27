---
kip: 10
title: Calls that every block makes by itself
kind: Chain
status: Last Call
created: 2026-12-26
requires: 5
---

## Summary

Before its first transaction, a block may call two contracts of the system: the one for random numbers ([KIP-11](kip-11.md)) and the scheduler ([KIP-12](kip-12.md)). Nobody has to send a transaction for that, and every node checks it.

## Reason

A contract cannot do anything by itself. On other chains, somebody runs a server that sends a transaction whenever an auction ends or a random number is ready. Such a server can fail, choose its moment, or stop. Here, a quiet network does not even make blocks, so a game could wait for hours until somebody pays for the next one.

## Rules

**The upgrade.** `"services": true` in an entry of `upgrades`, for KIP-10 to KIP-14 together. It needs `extended`, and a gas limit of at least 30 million from then on, or the largest scheduled calls would never fit. Programs that do not know it stop at its slot.

**When.** From the block of the upgrade on, every block does this after it has found its random number and paid out stakes, and before its first transaction. First for the contract of KIP-11, then for the one of KIP-12:

1. Read slot 0 of the contract as a number `n`.
2. The random numbers are due if `n` is not zero. The scheduler is due if `n` is not zero and not larger than the time of the block.
3. If it is due, call the contract. Else nothing happens.

**The call** comes from `0xffffFFFfFFffffffffffffffFfFFFfffFFFfFFfE`, with no KISI, a gas price of zero, and a gas limit of 10% of the gas limit of the block for random numbers and 15% for the scheduler. There is no gas for its bytes. The sender is not an account: its nonce does not change, and nothing about it is stored. Only if a call sends KISI to that address, that balance is kept like any other.

| Contract | Input |
|---|---|
| Random numbers | `run(bool fresh, uint256 validators)`. `fresh` tells whether the builder of this block has shown a link (KIP-4), or whether the network has no elected validators. `validators` is how many are elected, or 0 |
| Scheduler | `run()` |

**Fees.** The call answers with one word: how much KISI the block has earned. That amount moves from the contract to the fees of the block, which are split like those of any transaction. If the contract has less, it is what the contract has.

**Gas.** What the calls use is part of `gas_used` in the header, so it raises the base fee like everything else. It is not available to transactions of the same block.

**Failure.** If a call fails, it changes nothing, but its gas counts. The block is valid.

**Receipt.** If at least one call was made, there is one more receipt after those of the transactions: whether all calls worked, their gas together, and their logs in order. The results root covers it. For tools, its transaction hash is `T("KISI-v1/automatic", id of the block)`, and its place is the one after the last transaction.

**Blocks without transactions.** A validator whose turn it is builds a block if a transaction waits or if something is due. Whether something is, takes the same two reads of the state after the last block.

**Trying out.** `eth_call`, `eth_estimateGas`, `eth_simulateV1` and the checks of transactions that wait run no automatic calls. A call that is tried out from the address of the sender pays no gas price, whatever the base fee, so anybody can see what `run` would do.

## For tools

| Method | What it does |
|---|---|
| `eth_getLogs`, filters, `eth_subscribe` | Return the logs of automatic calls, with the hash and the place above |
| `eth_getTransactionReceipt` | Answers for that hash: `from` is the sender above, `to` is empty, `effectiveGasPrice` is 0 |
| `eth_getTransactionByHash` | `null` |
| `eth_getBlockReceipts` | Contains the extra receipt |
| `eth_getBlockByNumber` | Its `logsBloom` covers the logs. The list of transactions does not grow |
| `debug_traceBlockBy…`, `debug_traceTransaction` | Run the automatic calls first, but show only transactions |
| `kisi_getAutomaticCalls(block)` | The receipt, and for every call the contract, success, gas, what it paid to the fees, and who else has `received` KISI. `null` if a block made none |
| `kisi_getBlock` | The same as `automatic` |
| `kisi_getRules` | `services`, and the same in every entry of `upgrades` |
| `eth_call`, `eth_estimateGas`, `eth_createAccessList`, `eth_simulateV1`, `debug_traceCall` | Contracts see the base fee of the next block. It was zero before, so the prices of the two contracts would have been zero as well. The gas price of such a call stays zero |

A payment of KISI by an automatic call belongs to no transaction, and leaves no log unless a contract emits one. So nodes keep who had more KISI after each call, for wallets and explorers. That list is not part of the block. Everybody who runs the block gets the same one.

## Decisions

- **Only two contracts, which cannot be changed.** A list that somebody can add to would need somebody who decides.
- **A fixed share of every block**, taken from the room for transactions. So a block never gets heavier than without this KIP, and a full queue only waits longer.
- **Paid in advance.** What the contracts charge includes at least 800,000 gas per call. That is as much as a plain transfer costs, so nobody can make the network build blocks for less than with transactions.
- **Two reads per block** are all it costs while nothing is due.

## Effect on what exists

`eth_getLogs` can return logs that belong to no transaction. `eth_getTransactionByHash` does not know their hash, but `eth_getTransactionReceipt` does. Whoever counts receipts of a block has to expect one more.

## Security

| Danger | Answer |
|---|---|
| A builder leaves out what is due | Its block has another state root and results root, so nobody votes for it |
| A call that takes too long | The gas limit, as for any contract |
| A called contract that attacks the caller | The two contracts change their own state first, and give the called one a fixed amount of gas |
| A mistake in one of the contracts | It can fail, but it cannot stop the network, and it can only spend what was paid to it |

## Tests

`core/tests/services.rs`: installing, a pinned block with both calls, refused blocks, what is due, the room of transactions, traces, trying out, money sent to the sender. `core/src/ledger/execution/automatic.rs`: a failed call changes nothing, and no call pays more than its contract has. `chain/tests/network.rs`: a quiet network makes only the due blocks, the upgrade while the network runs with a late node, validators in browsers, snapshots, two blocks in a row. `node/tests/node.rs`: servers and browsers agree. `node/src/rpc/tests.rs`: the methods above.
