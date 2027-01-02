---
kip: 21
title: Private transactions
kind: Interface
status: Review
created: 2027-01-02
requires: 7, 8
---

## Summary

`kisi_sendTransaction` takes a wish: `{"private": true}`. The node then gives the transaction only to validators, and nobody else hears of it before it is in a block. If no block takes it within 5 minutes, everybody drops it.

## Reason

A transaction that waits is known to every node, also to every browser. Whoever watches can send one of their own that pays a higher tip and comes first. With an exchange, that is worth money: somebody sees a large purchase, buys before it, and sells after it at the expense of the buyer. On Ethereum, people avoid this by sending through a private RPC.

## Rules

**RPC.** The public RPC is enough, without a second address.

| Method | Parameters | Answer |
|---|---|---|
| `kisi_sendTransaction` | the transaction, and `{"private": true}` | Its hash |
| `kisi_getPrivateTransaction` | a hash | `{hash, expires}` while it waits, or else `null` |

- **A node never sends it in public instead.** If it is behind, or has no validator to give it to, it answers with an error and has sent nothing.
- Any other field in the wish is an error, and not ignored.
- It has to pay at least the base fee of the next block. Transactions that pay nothing cannot be private.
- **Programs have to ask `kisi_getPrivateTransaction` first**, with any hash. Nodes before this KIP do not know the method, and would ignore the wish and tell everybody.

**What a node keeps to itself.** The transaction, everything of the same sender with a higher number, and that there is anything: `txpool_status`, `eth_getTransactionByHash`, `eth_getTransactionBySenderAndNonce`, `eth_getTransactionCount` for `pending`, `kisi_prepareTransaction`, estimates, filters and subscriptions answer as if it was not there.

**Between nodes.** A new message, `Private`, holds transactions and the Unix time at which each one ends. It exists since version 6 of the protocol.

- A node only sends it over connections that **it has opened itself**, to nodes that take part in votes. Anybody can call a node and say that they are a validator.
- It sends it again every 15 seconds until the transaction is in a block or over.
- Only active validators keep what they get, for at most 5 minutes and 30 seconds, and nobody passes it on.
- All private transactions of a node together have at most 1 MB.

**Websites.** The method `send` of [KIP-7](kip-7.md) also takes `private: true`. The wallet shows the choice, and the user decides. Sessions cannot send private transactions.

**Wallets** must not sign another transaction of the same account while a private one waits. It would get the same number.

## Decisions

- **A parameter and not an address of its own.** Ethereum needs a second address, because wallets like MetaMask can change nothing else. Signatures of MetaMask do not count here anyway.
- **A method to ask first.** Without it, an old node would do the opposite of what was asked, and say that all is well.
- **An end.** Nobody can take back what only validators know. After its time, the number is free again.
- **No sessions.** Each key of a session can sign only once. If a private transaction ended without a block, the session could not go on.
- **Not encrypted.** Then not even validators could read it before its place in the block is fixed. That needs a key which they only have together, and there is nothing mature for that which withstands quantum computers.

## Effect on what exists

None without the wish. Validators and the server have to be updated, in any order and without a slot. Until the first validator is, the server refuses private transactions. Nodes of older versions never get the new message.

## Security

**This needs trust.** The server and all validators can read the transaction, and could use it or tell others. It protects from everybody else.

- From the moment in which a validator proposes the block, the transaction can be seen. The others have to check it. That is a few seconds before the block is final, and its place in that block does not change anymore. If the block is not accepted, whoever has seen it knows it.
- A validator that ignores the end could still put it into a block later. Whoever wants to be sure sends another transaction with the same number.
- The address from which somebody asks is known to the server, as with every request.
- It does not help against a validator that orders its own block to its advantage. Exchanges should also have a limit for the price, or settle all orders of a block at the same price.

## Tests

`chain/tests/network.rs` has a network with a spy that calls everybody and says it is a validator: `a_private_transaction_reaches_the_validators_and_nobody_else` and the tests after it. `nobody_hears_of_a_private_transaction` in `node/src/rpc/tests.rs` compares all answers with and without one. `web/tests/browsers.js hidden` pays from the wallet while the validator is frozen, and looks at two other nodes. Breaking any of these rules makes a test fail.
