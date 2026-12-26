---
kip: 3
title: Sessions with small signatures
kind: Chain
status: Last Call
created: 2026-12-25
requires: 2
---

## Summary

An account signs once with its real key and allows a set of 256 one-time keys to act for it, within limits that the chain enforces. Transactions in such a session have signatures of 433 instead of 2,420 bytes, and use a quarter of the gas.

## Reason

| | With the real key | In a session |
|---|---|---|
| Size of a payment | 2,539 bytes | 552 bytes |
| Gas of a payment | 782,700 | 186,600 |
| Payments in one block of 100 KB | 38 | 180 |

Opening a session costs about as much as one ordinary transaction and 220,000 gas for its entry, so it pays off with the second payment. A wallet can also skip the password for transactions within the limits.

## Rules

### Opening and closing

`Action` variant 6 is `Session`, with one of two variants:

| Number | Variant | Fields |
|---|---|---|
| 0 | `Open` | `root` (16 bytes), `expires` (`u64`, Unix time), `limit` (`u128`), `payments` (bool), `targets` |
| 1 | `Close` | `number` (`u64`) |

A target has `contract` (20 bytes), `functions` (list of 4 bytes each) and `tokens` (optional 32 bytes, a big-endian number).

1. The **number** of a session is the nonce of the transaction that opened it.
2. `expires` must be later than the block, by 7 days at most.
3. An account has at most 4 sessions. Sessions that are over do not count and are removed when the next one is opened or closed.
4. At most 8 targets with 8 functions each. The same contract may appear more than once.
5. Opening costs 1,000 gas for each byte that is stored: 220 plus the encoded targets.
6. Replacing the key of the account ends all sessions.

### Using a session

The signature is variant 3, `Session`: `index` (1 byte), `salt` (16), 18 chains of 16 bytes and 8 path nodes of 16 bytes, 433 bytes together.

Transaction number `n` of the account can only be signed with key `n - number - 1` of the session `number`. So **no key can be valid for two transactions of the chain**, and after 256 transactions of the account, whatever they are, the session is over.

A session can only make calls, batches and sponsored batches. For each step:

1. Without input, `payments` must be allowed. Then the money can go to anybody.
2. With input, its first 4 bytes must be a function of a target with that contract. There is no way to allow all functions.
3. If that target has a limit for `tokens`, the amount in `transfer`, `approve`, `increaseAllowance` and `transferFrom` is subtracted from it.

The values and the fee are subtracted from `limit`. The highest possible fee has to fit before the transaction runs, and afterwards only the real one counts. The fee of a sponsor does not count. If the transaction fails, only the fee counts.

### Keys

All hashes are SHA3-256. `T(tag, …)` is `SHA3(SHA3(tag) ‖ …)`, and everything is cut to its first 16 bytes. Numbers are little-endian unless noted.

```
prefix          = T("KISI-v1/session-key", account ‖ number as u64)
secret(k, c)    = T("KISI-v1/session-secret", seed ‖ k ‖ c)
step(k, c, p)   = SHA3(prefix ‖ 0 ‖ k ‖ c ‖ p ‖ link)      from position p to p + 1
leaf(k)         = SHA3(prefix ‖ 1 ‖ k ‖ 0 ‖ 0 ‖ end of all 18 chains)
join(level, i)  = SHA3(prefix ‖ 2 ‖ i ‖ level ‖ 0 ‖ left ‖ right)
digest          = T("KISI-v1/session-message", prefix ‖ k ‖ salt ‖ transaction id)
```

Each chain has 255 steps. The 16 bytes of the digest are 16 digits. `rest` is the sum of `255 - digit`, and its two bytes, big-endian, are the digits 17 and 18. The signature shows link number `digit` of each chain. `rest` must be **at most 1,250**, else the signature is invalid. The signer tries salts until that is so, about 260 of them:

```
salt = T("KISI-v1/session-salt", seed ‖ k ‖ transaction id ‖ attempt as u32)
```

[session_keys.py](reference/session_keys.py) is a second program that makes the same signatures.

### What a wallet must do

**A key that signs two different transactions gives itself away.** The chain cannot see this happen, because only one of them can get into a block. So a wallet has to:

1. write to the disk which transaction a key is for, **before** it sends the signature anywhere,
2. sign the same transaction again if it has to send it again, which gives the same signature,
3. use the real key to replace a transaction that is stuck,
4. never keep the same session on two devices.

## Decisions

- **Hashes instead of lattices.** FN-DSA has signatures of 666 bytes, but its standard is not finished, and it needs floating point numbers. HAWK was withdrawn in July 2026. The scheme here is the one of XMSS (RFC 8391, NIST SP 800-208) with a tree of 256 leaves, and needs only a hash.
- **16 bytes per link** give 128 bits against classical and about 64 bits against quantum search, for a key that lives 7 days at most and has a limit. The prefix keeps attacks on many sessions apart.
- **At most 1,250 steps** keep checking short: about 0.5 ms on a server, so 0.1 s for a block with 180 of them. ML-DSA-44 takes 0.12 ms. Without this limit, an attacker could choose digests that take three times longer.
- **The nonce chooses the key.** A list of used keys would grow the state with every transaction.
- **Functions must be named.** A first version allowed all functions of a contract except those that move tokens. But nobody can list all of these: NFTs, permits and new standards have others.

## Effect on what exists

Nothing changes for accounts without sessions. Contracts cannot tell how a transaction was signed.

## Security

| Danger | Answer |
|---|---|
| Somebody steals the keys of a session | They can spend at most `limit`, and only as allowed, until it ends or is closed |
| A website asks for too much | The wallet shows every limit. A session can never replace the key, stake, deploy, or open other sessions |
| A key signs twice | See above. The damage is the limit of the session |
| Old sessions of a stolen key | End when the key of the account is replaced |

This is our own combination of known parts. It has a second implementation and pinned values, but **nobody outside of this project has checked it yet**.

## Tests

`core/src/crypto/one_time.rs` and `core/src/session.rs`; `core/tests/extended.rs`: everything with `session` in its name; `chain/tests/network.rs`: `sessions_and_random_numbers_start_while_the_network_runs`.
