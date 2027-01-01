---
kip: 14
title: Names that end in .kisi
kind: Chain
status: Final
created: 2026-12-26
requires: 5
---

## Summary

An address can have a name such as `budi.kisi`. Names are rented for 1 to 10 years. Nobody can take one away, not even the makers of Kisinode.

## Reason

An address has 37 characters. People compare the first and the last few, and thieves make addresses that look the same there.

[KIP-20](kip-20.md) replaces the code of this contract, once its upgrade has started, and adds a waiting time of 60 seconds between the two steps.

## Rules

The contract is at `0x4b49534900000000000000000000000000000005`, with the source in `contracts/src/KisiNames.sol`. The upgrade writes the address of the community pool into its slot 0.

**Names** have 3 to 32 characters: `a` to `z`, `0` to `9` and `-`. A hyphen is not allowed at the start, at the end, or next to another one. In the contract, a name is a word of 32 bytes: the characters in ASCII without `.kisi`, then zeros. Wallets change capital letters to small ones, and refuse everything else.

| Length | Per year |
|---|---|
| 3 | 500 KISI |
| 4 | 100 KISI |
| 5 and more | 5 KISI |

A year is 365 days. The money goes to the community pool. What was sent too much comes back.

**Registering** takes two transactions, so that somebody who sees the second one waiting cannot simply copy the name:

1. `commit(bytes32 commitment)`, with `keccak256(abi.encode(name, owner, secret))`.
2. `register(bytes32 name, address owner, uint8 numYears, bytes32 secret)`, in a later block, and within a day.

For a day, nobody can send the same commitment again, so nobody can move its block and make `register` fail. The owner cannot be zero.

**Renewing.** Everybody can pay with `renew(bytes32 name, uint8 numYears)`. A name cannot be paid for more than 10 years ahead.

**The end.** When the time is over, the name leads nowhere. For 30 more days, it can only be renewed. Then it is free for everybody, and everything about it is forgotten. `record(name)` answers with the owner and the end, or zeros for a free name.

**What a name knows.** `resolve(name)` answers with the address, which is the one of the owner unless they have chosen another one with `setTarget(name, address)`, where zero means the owner. An address picks the name that others should see with `setPrimary(name)`, but only one that leads to it. `nameOf(address)` answers only while that is still true. After the target has changed, the name was transferred, or it was registered again, the address has to pick it again. `setPrimary(0)` picks none.

**Moving.** `transfer(name, address)` gives a name to somebody else, who is then its owner and its target. Only the owner can call `setTarget` and `transfer`, and only before the end.

**Names that nobody can have**, because they would help thieves: `admin`, `administrator`, `community`, `explorer`, `faucet`, `foundation`, `help`, `kisi`, `kisinode`, `kisiscan`, `node`, `official`, `root`, `security`, `staking`, `support`, `system`, `team`, `treasury`, `validator`, `wallet`.

## Decisions

- **Rent instead of a price.** Names that nobody uses become free again.
- **Short names cost more**, because there are few.
- **No auction, no judge, no owner of the contract.** Whoever is first gets the name. That also means that nobody can help if somebody registers the name of another person or company.
- **Only plain letters.** With other alphabets, two names could look the same.
- **A word instead of a text**, which makes every name take exactly one slot.

## Effect on what exists

None. Addresses work as before.

## Security

- **Whoever builds blocks could still take a name.** A commitment only has to be one block old. A validator that sees `register` waiting could hold it back for one block, commit to the name in that block, and register it first in the next one. A later version of the contract would prevent this with a waiting time between the two steps.
- **Wallets must always show the address next to the name**, and ask the own node, never a server.
- `0` and `o`, or `1` and `l`, look alike. Showing the address is the only protection.
- A name can lead to somebody else after it was sold or has run out. A wallet looks it up again for every payment, and warns if the answer differs from the last time.

## Tests

`core/tests/services.rs`: `names_are_rented_and_pay_the_community_pool`, and the installing of the contract with its pool.
