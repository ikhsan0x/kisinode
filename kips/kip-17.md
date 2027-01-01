---
kip: 17
title: Shared wallets
kind: Interface
status: Last Call
created: 2027-01-01
requires: 5
---

## Summary

Money that belongs to several people, such as the cash box of a class. It only moves if enough of them agree, for example two of three.

## Reason

With one key, one lost phone or one dishonest person is enough to lose everything.

## Rules

Source: `contracts/src/kit/SharedWallet.sol` and `SharedWalletFactory.sol`, compiled with Solidity 0.9.0. The factory of the public network is `0x4AB6193cE351DbE688016d8EC5cC785C6E5A95c6`.

**Making one.** `createWallet(address[] owners, uint8 threshold, bytes32 salt)` of the factory. 1 to 16 owners, without zero, the wallet itself or anybody twice. The address follows from exactly these values (`walletAddress`), so money can wait there before, and it does not matter who creates it. `walletAddress` fails if such a wallet can never exist. If it exists already, nothing happens, unless it has other owners by now. Then `createWallet` fails.

**Only `isWallet(address)` of the factory and its event `WalletCreated` prove that a wallet is a real one.** Anybody can make a contract with the same code and the same answers that has hidden more owners in its storage.

**Spending** takes three steps, and every owner can do each of them:

1. `propose((address to, uint256 value, bytes data)[] calls, uint40 deadline)`. Whoever proposes agrees as well. The deadline is 90 days ahead at most.
2. `approve(uint256 id)`, until `threshold` owners have agreed. Or somebody else sends their signature with `approveFor(uint256 id, address owner, bytes signature)`.
3. `execute(uint256 id, calls)`, with the same calls. All of them happen, or none.

The contract only keeps the hash of the calls, and the event `Proposed` has them in full. `revoke(id)` takes the own approval back. It also ends an own signature that nobody has sent yet. Whoever has proposed can `cancel(id)`.

**Signatures** are about EIP-712 data with the domain `Kisi Shared Wallet`, version `1`, chain and wallet: `Approval(uint256 id,bytes32 callsHash,uint256 deadline,uint256 version)`. The version goes up with every change of owners. They are checked as in [KIP-16](kip-16.md).

**Changing the owners** is a proposal in which the wallet calls its own `setOwners(address[], uint8)`. It ends all others that wait.

A wallet takes KISI, tokens and unique tokens.

## Decisions

- **Every approval is a transaction or a signature that belongs to one proposal.** Nobody has to trust what a website has put together outside of the chain.
- **New owners end what waits**, because nobody could tell anymore who has agreed to what.
- **No modules, no `delegatecall`, no upgrades, no exceptions for small amounts.** Most wallets like this that were robbed had one of these.
- **Only owners execute**, so they also decide about the moment.

## Effect on what exists

None.

## Security

- **If more owners lose their keys than the threshold allows, the money is gone.** Nobody can help.
- Owners should compare the calls before they agree, not only the number of the proposal. A signature only shows their hash, so a wallet has to compare it with the event.
- Contracts that pay with `transfer` or `send` of Solidity give only 2,300 gas, which is too little for this wallet.
- The factory only makes wallets that start with the owners in their address. Choose a new `salt` for each.
- A call with data to an address without code is refused, because it would do nothing and look like a success.
- The proposal counts as done before its calls are made, so none of them can do it again.

## Tests

`core/tests/kit.rs`, among them `a_called_contract_cannot_do_it_twice` and `new_owners_end_everything_that_waits`.
