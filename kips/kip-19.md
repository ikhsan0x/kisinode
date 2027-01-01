---
kip: 19
title: Stake in the Ethereum view, and limits of the public RPC
kind: Interface
status: Draft
created: 2027-01-01
requires: 8
---

## Summary

Tools for Ethereum no longer see a delegation as a payment to the validator. Simulations get a limit for all of their gas together, and the public RPC limits open connections and slow readers.

## Reason

Ethereum has no word for stake. Until now, a delegation looked like a payment of KISI to the validator in `eth_getTransactionByHash`, although the stake still belongs to its sender. Somebody could show such a transaction to an exchange or a shop as a payment that never arrived.

`eth_simulateV1` allowed 100 calls with the gas of a whole transaction each. That could take many seconds, while others waited for their turn.

## Rules

**Stake.** For every transaction about stake, `to` is the sender and `value` is `0x0`, in all `eth_` methods and in the first entry of a trace. `kisi_getBlock` still tells the validators and the amounts.

**Simulations.** Before each call, `eth_simulateV1` adds up the gas that all calls before it have used, in all blocks. From 50,000,000 on, it stops with error `-32005`.

**Connections.** Every RPC port has

| Limit | Value |
|---|---|
| Open connections of all visitors | 600 |
| Open connections of one address, if it is known | 60 |
| Time for a whole request to arrive, and between two requests | 75 seconds |
| Slowest reader | 64 KB in 20 seconds |

One address counts with its whole /64 of IPv6. A whole /48 gets four times as much as one visitor, for connections and for computing time.

**Filters.** One visitor can have 50 of the 1,000 filters. `eth_getFilterChanges` tells at most 100 blocks at once, and the rest with the next question.

**Websites.** The RPC that is only for the own machine answers `403` to every request with an `Origin` header, unless it belongs to an extension of the browser. Until now, only WebSockets did so.

## Decisions

The sender instead of no recipient at all: tools take a transaction without a recipient for a new contract. An own type of transaction would be clearer, but most libraries refuse types that they do not know.

## Effect on what exists

Websites could never read the answers of the RPC for the own machine, so nothing that works stops working. Programs that read delegations from `eth_` methods have to use `kisi_getBlock`. Balances, hashes and receipts stay the same. Simulations with less gas than a full block are not affected.

## Security

A validator cannot pass a delegation off as a payment anymore. Programs that only look at `value` see nothing that has moved, which is right: the balance of the validator does not grow.

Behind a proxy, all connections come from the address of the proxy. So the limit for one address does not apply there, and the proxy needs its own.

## Tests

`every_kind_of_transaction_is_described`, `one_request_cannot_simulate_for_long`, `nobody_can_take_all_filters`, `many_new_blocks_are_told_in_parts`, `websites_cannot_ask_the_node_on_the_same_machine` and the tests of `node/src/rpc/listener.rs` and `node/src/rpc/limit.rs`. They notice when stake is shown with its amount, or when a slow reader keeps its connection.
