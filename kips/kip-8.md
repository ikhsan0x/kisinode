---
kip: 8
title: RPC methods for developers
kind: Interface
status: Last Call
created: 2026-12-26
requires: 2, 3, 4
---

## Summary

Adds what tools for Ethereum expect from a node: subscriptions, filters, traces and simulations. Methods that cannot work here explain why.

## Reason

viem, ethers, Foundry and Hardhat could read the chain and nothing more. Without events that arrive by themselves, websites ask again and again. Without traces, nobody finds out why a contract has refused something.

## Rules

| Group | Methods | Limits |
|---|---|---|
| WebSocket, at the same address | `eth_subscribe`, `eth_unsubscribe` for `newHeads`, `logs`, `newPendingTransactions` | 20 subscriptions per connection, 200 connections |
| Filters | `eth_newFilter`, `eth_newBlockFilter`, `eth_newPendingTransactionFilter`, `eth_getFilterChanges`, `eth_getFilterLogs`, `eth_uninstallFilter` | 1,000 filters, forgotten after 5 minutes without a question |
| Traces | `debug_traceTransaction`, `debug_traceCall`, `debug_traceBlockByNumber`, `debug_traceBlockByHash` | Only `callTracer`, for the last 1,000 blocks |
| Trying out | `eth_simulateV1`, `eth_createAccessList`, changes of accounts and of the block in `eth_call` and `eth_estimateGas` | 16 blocks, 100 calls, 1,000 changes |
| Small ones | `web3_sha3`, `txpool_status`, `eth_getTransactionBySenderAndNonce` | |
| Kisinode | `kisi_getSessions`, `kisi_getRandomness`, `kisi_getRules` | |

**`kisi_prepareTransaction`** also takes `calls` (a batch), `sponsor`, `session: true` (for a key of a session), or `action` in the encoding of the network.

**`kisi_getSessions`** tells number, root, end, limits, and what is left of each open session.

**`eth_createAccessList`** always answers with an empty list and the gas of the call. Transactions here cannot carry such a list, and it would not save anything.

**Reasons.** `eth_getProof` and `eth_sendRawTransaction` do not exist, and the error says what to use instead: the tree of the state is another one, and signatures of Ethereum do not count here.

**Work.** Everything counts towards the same share of working time that every visitor has.

## Decisions

- **Only `callTracer`.** A list of every single step can be thousands of times larger than the transaction, and one request could fill the memory of a small server.
- **WebSockets at a node of your own refuse websites.** Their requests carry an `Origin`, and browsers do not protect WebSockets like other requests. The public address allows them, because it only knows what is public.
- **Proofs of the state wait for light nodes**, which will decide on their format.

## Effect on what exists

None. No answer has changed.

## Security

Traces and simulations run contracts again. They are limited by the gas of a block, the limits above and the working time. Tests send nonsense to every method.

## Tests

`node/src/rpc/`: tests next to each method; `contracts/test.ts` with viem and ethers against a real node.
