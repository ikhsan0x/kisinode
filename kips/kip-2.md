---
kip: 2
title: Batches and sponsored fees
kind: Chain
status: Last Call
created: 2026-12-25
---

## Summary

One transaction can carry up to 16 calls that succeed or fail together. Another account can pay its fee.

## Reason

Every signature has 2,420 bytes and costs 726,000 gas. Allowing a contract to take tokens and then using it takes two of them today, and between both the tokens can be left in a state nobody wanted. Somebody without KISI cannot do anything at all, so a website cannot invite people who have never owned a coin.

## Rules

**New actions.** `Action` gets two variants in `borsh`:

| Number | Variant | Fields |
|---|---|---|
| 4 | `Batch` | `steps` |
| 5 | `Sponsored` | `sponsor` (20 bytes), `steps` |

`steps` is a list of 1 to 16 steps, each with `to` (20 bytes), `value` (`u128`) and `input` (bytes). A step cannot create a contract directly. It can call a factory, see [KIP-5](kip-5.md).

**New signature.** `Signature` gets variant 4, `Sponsored`, with the signature of the sender (`0` ML-DSA-44, or `1` session, see [KIP-3](kip-3.md)) and that of the sponsor (2,420 bytes).

1. The sender signs the id of the transaction as before. The id covers the address of the sponsor and all steps.
2. The sponsor signs the same id with ML-DSA-44 and the context `KISI-v1/sponsor`.
3. The sponsor must have a key on the chain already, and must not be the sender.
4. A signature with a sponsor and a transaction without one, or the other way round, is invalid.

**Running.** The steps run in order, and each sees what the ones before have done. `msg.sender` and `tx.origin` are always the sender. If one step fails, no step has any effect, the receipt says `failed` and carries the answer of that step, and the fee is still paid. The nonce of the sender grows by 1 for the whole transaction. The logs of all steps are in one receipt, and the answer is that of the last step.

**Gas.** 21,000, 300 per byte and 9,000 per step at the start, then what the steps use. All steps together have the limit for work of a single call (16,777,216), see [KIP-6](kip-6.md).

**Money.** The sender pays the values of all steps. The fee is paid by the sponsor if there is one, else by the sender. At the start, the sender needs all values, plus the highest fee without a sponsor. The sponsor needs the highest fee.

## Decisions

- **Not EIP-7702 or EIP-4337.** Both put a contract in front of the account, and every user would pay for its code and its checks. Here the rules are part of the chain and cost 9,000 gas.
- **The sponsor signs the transaction itself**, not a permission for any transaction. So it knows exactly what it pays for.
- **No refund in tokens.** A website can add a step that pays the sponsor in tokens. This needs no rule.

## Effect on what exists

Old transactions keep their encoding, id and price. A node without this upgrade stops at its slot.

## Security

| Danger | Answer |
|---|---|
| A sponsor signs for many transactions but can pay only one | The queue of a node adds up what a sponsor has promised, and refuses more. A block checks again |
| A contract sees the money that is set aside for gas | The EVM takes the highest fee before it starts, so the balance is right during each step |
| 16 heavy steps in one transaction | They share one limit for work |
| The sender changes the steps after the sponsor has signed | Then the id is another one, and the signature of the sponsor does not fit |

A sponsor can lose fees to a sender whose steps fail on purpose. Websites should try out a transaction before they sign, and limit how often somebody may ask.

## Tests

`core/tests/extended.rs`: `a_batch_does_everything_or_nothing`, `a_batch_has_no_more_time_than_one_call`, `a_sponsor_pays_for_somebody_without_money`. `chain/tests/network.rs`: `sessions_and_random_numbers_start_while_the_network_runs`.
