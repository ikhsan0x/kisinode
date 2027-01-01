---
kip: 4
title: Random numbers
kind: Chain
status: Final
created: 2026-12-25
---

## Summary

Every block carries a random number that nobody could know when the validators committed to it. Contracts get it as `block.prevrandao`, and the order of the validators depends on it too.

## Reason

`block.prevrandao` is the id of the previous block today, which everybody knows before they send a transaction. So a lottery on Kisinode can be cheated by anybody. The usual solution, RANDAO with BLS signatures, breaks with a quantum computer.

[KIP-20](kip-20.md) changes rules 4 and 8 for blocks without a link, once its upgrade has started.

## Rules

1. **Links.** A validator makes a secret and hashes it 1,024 times: `next = T("KISI-v1/random-link", link)`. `T(tag, …)` is `SHA3-256(SHA3-256(tag) ‖ …)`.
2. **Commitment.** The check-in for a period can carry the last link: `StakeAction` variant 6, `CheckInWithLink`, with `period` (`u64`) and `link` (32 bytes). It counts from the next period on. If the block belongs to another period than the one it names, only the check-in counts, not the link.
3. **Showing.** A block has to show the link before the one that was shown last by its proposer. A wrong link makes the block invalid. If the proposer has no commitment, or has shown all links, the field is zero.
4. **Mixing.** `mix = T("KISI-v1/random-mix", mix of the previous block ‖ fresh ‖ height as u64)`. `fresh` is the link, or the id of the previous block if there is none.
5. **Header.** Blocks after the upgrade have bit 16 set in `version`, and 64 more bytes at the end of the header: `reveal` and `mix`.
6. **Contracts.** `block.prevrandao` is `mix` of the block that they run in. Calls that are only tried out get another number, never the real one.
7. **Old numbers.** The function `0x4b03` takes a height as a word of 32 bytes and answers with the `mix` of that block, for the last 256 blocks including the current one. Else it answers zero. It costs 2,100 gas.
8. **Validators.** The seed for the order of the next validators is `mix` of the block before the election.

A validator derives its secret from its key, the network and the period of the check-in: `T("KISI-v1/random-secret", signature)`, where the signature is ML-DSA-44 without randomness, with the context `KISI-v1/random`. So a server that has lost its data can still show its links. This is a recommendation. The chain does not see how a secret was made.

## What it is good for, and what not

**This is like RANDAO, not a number that is only for you.** The proposer knows its link before the others. If it does not like the result, it can leave its turn to the next one, and lose the fees of that block. So one validator can sometimes choose between two numbers.

**A validator that builds two blocks in a row knows even more.** Everybody can calculate whose turn it is for a whole period. If block `n` and block `n + 1` have the same builder, it knows both of its links, and so the number of block `n + 1`, while it still chooses what goes into block `n`. In a quiet network it can arrange that, because it decides when it sends the transaction that makes the next block. **So never use the number of the next block if a validator could take part and win something.** [KIP-11](kip-11.md) waits for the links of at least two validators, and closes this gap.

| Use | Good enough? |
|---|---|
| Games, drawing lots, random pictures | Yes |
| A lottery worth more than the fees of a few blocks | No, wait for several blocks, or do not do it |

**Never use the number in the same transaction that places the bet.** The caller could be a contract that undoes everything if it loses. Take the bet first, and use the number of a later block. `KisiRandom.sol` does exactly that, which is enough against everybody but the validators.

## Decisions

- **Links instead of single secrets:** one commitment per period is enough, and there is nothing to choose later.
- **No penalty for a proposer that does not show up.** It would also punish validators that are offline for a moment. The fees of the block are the penalty.
- **A block without a commitment is still valid.** Else a validator that has just joined could not build blocks, and four broken servers could stop the network.

## Effect on what exists

`prevrandao` was a hash before and is one now. Whoever reads headers has to read 64 more bytes when bit 16 is set.

## Security

| Danger | Answer |
|---|---|
| Choosing the secret after seeing the numbers of others | A commitment only counts in the next period, when many others have been mixed in |
| Skipping a turn | Possible, and the reason for the limits above |
| Two blocks in a row | The builder knows the second number in advance. Ask with KIP-11 instead |
| All validators together | Know every number in advance. Then they could also decide everything else |
| Trying out a call to learn the number | Gets a different one |

## Tests

`core/src/randomness.rs`; `core/tests/extended.rs`: `every_builder_has_to_show_its_next_link`, `contracts_get_the_random_number`, `random_numbers_are_spread_evenly`; `chain/tests/network.rs`: `sessions_and_random_numbers_start_while_the_network_runs`. [session_keys.py](reference/session_keys.py) calculates the same links and mixes.
