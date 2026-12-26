---
kip: 5
title: Contracts and functions that are always there
kind: Chain
status: Last Call
created: 2026-12-25
requires: 4
---

## Summary

The upgrade installs four contracts that tools for Ethereum expect at fixed addresses, makes the ids of the last blocks readable, and adds a function that checks the signature of an account with its current key.

## Reason

- Tools such as viem and Foundry use Multicall3 and the CREATE2 factory at the same addresses on every chain. On other chains, somebody sends a transaction that was signed in advance with ECDSA. **That is impossible here**, because Kisinode has no ECDSA accounts.
- `blockhash(n)` only knows the previous block, because browsers throw old blocks away.
- A contract can check an ML-DSA signature with `0x4b01`, but it has to know the key of 1,312 bytes, and does not notice when the account replaces its key.

## Rules

**Contracts.** The first block after the upgrade writes their code. Nothing changes if there is code already.

| Address | Contract | Hash of the code (Keccak-256) |
|---|---|---|
| `0x4e59b44847b379578588920cA78FbF26c0B4956C` | CREATE2 factory of Arachnid | `0x2fa86add0aed31f33a762c9d88e807c475bd51d0f52bd0955754b2608f7e4989` |
| `0xcA11bde05977b3631167028862bE2a173976CA11` | Multicall3 | `0xd5c15df687b16f2ff992fc8d767b4216323184a2bbc6ee2f9c398c318e770891` |
| `0x0000F90827F1C53a10cb7A02335B175320002935` | Ids of old blocks (EIP-2935) | `0x6e49e66782037c0555897870e29fa5e552daf4719552131a0abce779daec0a5d` |
| `0x4b49534900000000000000000000000000000001` | WKISI, the coin as a token | `0xc6191721264aa71e7cd484b5ac2ab447d4c1ee8e2374a1506a4812d04ae644b5` |

The first three are byte for byte the same as on Ethereum. WKISI works like WETH, with the source in `contracts/src/WrappedKisi.sol`. Its address starts with `KISI` in ASCII.

**Old blocks.** Before its first transaction, every block stores the id of the previous one in slot `(height - 1) mod 8191` of the third contract. `blockhash(n)` reads it for the last 256 blocks. For older ones, up to 8,191, call the contract with the height as 32 bytes.

**Signatures of accounts.** The function `0x4b02` takes 2,484 bytes: the address as a word of 32 bytes, a message of 32 bytes, and a signature of 2,420 bytes. It answers 1 if the signature was made with the **current** key of that account and the context `KISI-v1/contract`, else 0. It costs 37,600 gas: those of `0x4b01`, and 2,600 for reading the key. An account that has never sent a transaction has no key on the chain yet, so the answer is 0.

## Decisions

- **Written by the upgrade, not by a transaction**, since nobody can sign the usual transactions here.
- **Not added:** P-256 and BLS12-381. Both break with a quantum computer, and are slow in browsers. EIP-4844, because this chain has no blobs.
- **`0x4b02` answers 0 instead of failing**, like `ecrecover` answers with an empty address.

## Effect on what exists

`blockhash` answers for 256 blocks instead of one, beginning with the first block after the upgrade. Code at these four addresses cannot exist, because nobody can find a key or a deployer for them.

## Security

A session key cannot sign for `0x4b02`, because only the key of the account counts. After an account has replaced its key, all signatures of the old key stop working at once. Contracts that accept a signature should remember that they did, and put their own address and the number of the network (5474) into the message.

## Tests

`core/src/system.rs`: `the_code_never_changes`; `core/tests/extended.rs`: `system_contracts_work`, `old_block_ids_are_known`, `contracts_check_signatures_of_accounts`; `contracts/test.ts` with viem and ethers.
