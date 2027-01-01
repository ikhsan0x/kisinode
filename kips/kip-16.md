---
kip: 16
title: Tokens and collections from a factory
kind: Interface
status: Last Call
created: 2027-01-01
requires: 5
---

## Summary

A contract makes tokens (ERC-20) and collections of unique tokens (ERC-721) with one transaction. Their owners can also allow somebody to spend them with a signature, which others can send and pay for.

## Reason

- Every token that the website makes today has its own copy of the code. That costs 4.6 million gas. From the factory, it is 2.7 to 2.9 million.
- All tokens of the factory have the same tested code, so explorers know what they can and cannot do.
- There is no simple way to make unique tokens yet, such as certificates of a class.
- `permit` of ERC-2612 takes a signature of Ethereum (`v`, `r` and `s`). No account of Kisinode can make one, and a signature of 2,420 bytes does not fit there.

## Rules

Source: `contracts/src/kit`, compiled with Solidity 0.9.0. The factory of the public network is `0xEAF04Bb89476A62df19Bef77581f06C766b9ca2b`. Nobody owns the factory, and it has no power over what it has made.

**`KisiFactory`**

| Function | What it does |
|---|---|
| `createToken((string name, string symbol, uint8 decimals, uint256 supply, uint256 cap, address owner), bytes32 salt)` | Makes a token. The caller gets `supply` |
| `createCollection((string name, string symbol, string baseUri, uint256 maxSupply, address owner), bytes32 salt)` | Makes a collection |
| `tokenAddress(address creator, bytes32 salt)`, `collectionAddress(…)` | The address, also before it exists. It does not depend on name or supply |
| `creatorOf(address)` | Who has made it here, or zero |

**Only `creatorOf` and the events `TokenCreated` and `CollectionCreated` prove that something comes from the factory.** Anybody can make a contract with the same code that has written into its storage before, such as a token with units that no function shows.

What it makes are clones (ERC-1167) of `tokenCode()` and `collectionCode()`, with CREATE2 and `keccak256(abi.encode(creator, salt))`. Names have 1 to 64 bytes, symbols 1 to 16, and there are 18 decimals at most.

**Tokens** work like those of OpenZeppelin, with the same errors (ERC-6093). In addition:

- With an owner, `mint(address, uint256)` makes more, up to `cap`. Without one (zero), there can never be more than `supply`, and `cap()` says so. After `renounceOwnership()` too.
- `burn(uint256)` and `burnFrom(address, uint256)` destroy tokens.
- `permit(address owner, address spender, uint256 value, uint256 deadline, bytes signature)` is the form of ERC-7597.

**Collections** number their tokens from 1. Only the owner can make them, with `mint(address to, string uri)` or `mintMany(address[], string[])`, and never more than `maxSupply` in all, destroyed ones included. `mint` asks a receiving contract like `safeTransferFrom` does. `mintMany` does not, or one receiver could stop it for all others. `tokenURI` is `baseUri` and the link of the token, or its number if it has none. It is empty if both are. None of these texts ever changes. `permit(address spender, uint256 tokenId, uint256 deadline, bytes signature)` follows ERC-4494.

**Signatures** are about EIP-712 data with the domain `name` (of the token), version `1`, chain and contract:

```
Permit(address owner,address spender,uint256 value,uint256 nonce,uint256 deadline)
Permit(address spender,uint256 tokenId,uint256 nonce,uint256 deadline)
```

The function `0x4b02` of [KIP-5](kip-5.md) checks them against the current key of the account. If the owner is a contract, it is asked with `isValidSignature` (ERC-1271). Nonces of tokens count per owner. Nonces of a unique token go up with every permit, every `approve` and every transfer, so an old signature never works for the next owner, and `approve(0, id)` ends all that wait.

## Decisions

- **Not OpenZeppelin itself.** Its newest version (5.7.0) only accepts Solidity 0.8, and its `permit` only signatures of Ethereum. The logic and the errors are the same.
- **Clones instead of copies**, because every byte of code costs 1,000 gas ([KIP-6](kip-6.md)).
- **Links never change.** A certificate that its maker can rewrite proves nothing. But the page behind an ordinary link can still change, so use `ipfs://`.
- **No fees on transfers, no blocking of accounts, no pause.** If `creatorOf` knows a token, it has none of these.
- **No `v`, `r`, `s` form of `permit`** that always fails. Tools then see that it is missing.

## Effect on what exists

None. Tokens that exist stay as they are.

## Security

- **An account that has never sent a transaction cannot sign**, because the chain does not know its key. It can send a transaction that somebody else pays for instead ([KIP-2](kip-2.md)).
- After an account has replaced its key, signatures of the old one are worthless.
- `permit` can be sent by anybody who has seen it. A contract that calls it should go on if it fails and the allowance is there already.
- **Signatures for tokens** (not unique ones) that nobody has sent yet stay good until their deadline, as on Ethereum. To end one, use up its nonce with a permit of 0. So choose a deadline of minutes.
- A token can have any name, also that of another one. Only the address tells them apart.

## Tests

`core/tests/kit.rs`, with real blocks and real signatures. Every error is compared byte for byte.
