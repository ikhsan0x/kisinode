---
kip: 11
title: Random numbers on request
kind: Chain
status: Final
created: 2026-12-26
requires: 4, 10
---

## Summary

A contract asks for random numbers and gets them a few seconds later, in a call that the network makes by itself. At least two different validators have to show a secret after the question before there is an answer.

## Reason

KIP-4 gives every block a random number, and advises to use the one of the next block. **That is not enough against a validator.** The turns of the validators are known for a whole period. Whoever builds block `n` and also gets block `n + 1` knows both of its links, and so the number of block `n + 1` while it still chooses what goes into block `n`. In a quiet network, a validator can even arrange this, because it decides when it sends the transaction that makes the next block. Nobody else can do that, but a lottery should not have to trust 4 validators.

It is also hard to use correctly: somebody has to send a second transaction, and to do so within 256 blocks.

[KIP-20](kip-20.md) replaces the code of this contract, once its upgrade has started. From then on, what is decided never ends without an answer.

## Rules

The contract is at `0x4b49534900000000000000000000000000000003`, with the source in `contracts/src/KisiVrf.sol`.

**Asking.** `requestRandomWords(uint32 numWords, uint32 callbackGasLimit, uint8 validators)` returns the id of the request.

| | Limits |
|---|---|
| `numWords` | 1 to 16 |
| `callbackGasLimit` | 20,000 to 2,500,000 |
| `validators` | 2 to 4 |
| Price | `(callbackGasLimit + 800,000 + 1,000 × numWords) × base fee` of the block. The rest comes back at once. A sender that cannot take KISI has to send the exact price |

**Which block decides.** For a request in block `h`, it is the first block `d` for which `validators` different builders of the blocks `h + 1` to `d` have shown a link. If the network has fewer validators than that, all of them are enough, counted as of block `d`. A network without elected validators needs one builder. This does not depend on when the answer is delivered.

The contract keeps the four builders that showed a link most recently, by the lowest 64 bits of their address. Two that share these bits count as one, which can only delay an answer. It learns about a block from `run` of [KIP-10](kip-10.md). A block whose call failed does not decide, and its link does not count.

**The numbers** are `keccak256(abi.encode(mix, id, i))` for `i` from 0, where `mix` is the random number of block `d` from KIP-4. Everybody can check that later: the event `Fulfilled` names `d` and `mix`.

**Delivery.** In block `d`, the network calls `rawFulfillRandomWords(uint256 id, uint256[] words)` of the contract that has asked, with exactly `callbackGasLimit` gas. If there is not enough gas left in that block, the next one goes on. Requests with the same number of validators are served in the order of asking. If the call fails, it is not repeated. The event tells whether it worked, and the numbers can still be computed from its `mix`. While the callback runs, the request is already gone.

**No answer.** After 255 blocks without an answer, the request ends. The price belongs to whoever has asked. `refunds(address)` shows it, and `claim(address to)` sends what belongs to the sender of that call to `to`. So a contract that asks needs a function of its own that calls it.

**Waiting requests make blocks.** Slot 0 holds how many requests wait. As long as there are any, every slot has a block.

## Decisions

- **Two validators by default.** One of them may be the one that wants to cheat. The other one's link is unknown to it when it places the bet. Three or four protect against validators that work together.
- **Not a threshold signature**, as in drand and in most chains with a random beacon. All practical ones use BLS, which a quantum computer breaks.
- **Not a VRF with lattices.** The proofs we have found take about 5 KB for each number, and a key is only good for a few. The links of KIP-4 do the same with hashes: a validator cannot choose what it shows, and everybody can check it.
- **The name of the callback is the one of Chainlink**, so that contracts need few changes.
- **What is not used of the gas is not paid back.** The block has to keep room for all of it.

## What it cannot do

**The last validator can still refuse.** Whoever is about to show the deciding link sees the result a moment before the others. If it does not like it, it can leave its turn to the next one, and lose the fees of that block. So one validator can sometimes choose between two results, but never pick one. Use this for games and drawing lots, not for amounts that make it worth it for a validator to lose its turns.

## Effect on what exists

None. `KisiRandom.sol` stays, and its text and KIP-4 now say what a validator can do.

## Security

| Danger | Answer |
|---|---|
| A validator that builds two blocks in a row | Knows its own links, but not the one of the second validator |
| Delaying the delivery until the number fits | The deciding block is fixed by the rules, not by the delivery |
| A request that nobody answers makes blocks forever | It ends after 255 blocks |
| Many requests at once | Each one pays, and all of them together get at most 10% of a block. The queues for 2, 3 and 4 validators take turns at being first |
| A callback that calls back | The request is already gone when the callback runs |
| A network without elected validators | The appointed ones are trusted, as for everything else: one builder is enough, and it may know the number of the next block |

## Tests

`core/tests/services.rs`: different builders for 2, 3 and 4 validators, refunds after 255 blocks, a random mix against a model, and that `run` cannot run out of gas, with the measured cost of each part against the reserves of the contract (`the_bounds_of_the_contracts_hold`). `chain/tests/network.rs`: `two_blocks_in_a_row_do_not_tell_the_answer_to_a_request`.
