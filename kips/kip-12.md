---
kip: 12
title: Scheduled calls
kind: Chain
status: Last Call
created: 2026-12-26
requires: 10
---

## Summary

Anybody can pay in advance for a call that the network makes later, once or again and again. No server has to run for that.

## Reason

Auctions end, subscriptions are due, and rewards have to be shared out, but a contract cannot start anything itself. Services that do this elsewhere have to be trusted to be there.

## Rules

The contract is at `0x4b49534900000000000000000000000000000004`, with the source in `contracts/src/KisiScheduler.sol`.

`schedule(address target, bytes data, uint96 value, uint32 gasLimit, uint64 start, uint32 interval, uint32 runs)` returns the number of the job. The KISI sent with it are its deposit.

| | Limits |
|---|---|
| `start` | Unix time in seconds, later than now, and at most 10 years ahead |
| `target` | Not zero, and not the scheduler itself |
| `interval` | 0 for one call, else at least 60 seconds |
| `runs` | With an interval: how often, or 0 for as long as the deposit lasts. Without one: 0 or 1 |
| `gasLimit` | 20,000 to 2,500,000 |
| `data` | At most 1,024 bytes |
| `value` | KISI for every call, from the deposit |
| Deposit | At least `value` and the highest possible cost of one call at the current base fee |
| Jobs per owner that are not over | 100 |

**Order.** Jobs run by their time, and in the order of their numbers if that is the same. Slot 0 holds the time of the next one, or zero.

**A call** costs `(gas used + 800,000) × base fee`. What is used includes the work of the scheduler for this job. The highest possible cost is `(gasLimit × 64/63 + 1,200,000 + 400 × bytes of data + 800,000) × base fee`, and nobody is charged more. `runCost(uint256 id)` adds `value` to it. Before it runs a job, the scheduler checks:

1. If the deposit does not cover `value` and the highest possible cost, the job is **paused**.
2. If the gas that is left in this block may not be enough, everything that is due waits for the next block.

Then it plans the next time, and calls `target` with `value`, `data` and exactly `gasLimit` gas, plus the 2,300 that the EVM adds to a call with `value`. A block needs a gas limit of at least 30 million, or the largest jobs would never fit, see KIP-10.

**The next time** is `interval` later than the last planned one. If that has passed as well, it is the first one of the same rhythm that has not. Missed calls are not made up for.

**Failure.** A call that fails is paid for, but gives back its `value`. After 3 failures in a row, the job is paused.

**Afterwards.** When a job is over or cancelled, the rest of the deposit is credited to the owner, who sends it to an address with `claim(address to)`. `topUp(uint256 id)` adds to the deposit, and everybody may call it. If the owner calls it, a paused job goes on, with its count of failures at zero: with its next time, or in a minute if it is a single call whose time has passed. Somebody else cannot make a job go on, or they could let a failing one spend the money of its owner. Only the owner can `cancel(uint256 id)`, but not during a call of the same job.

**Who is calling?** For the target, the sender is the scheduler. `currentJob()` answers with the number and the owner of the job that runs right now. **A contract must check that owner.** Everybody can schedule a call to everything.

## Decisions

- **By time and not by height**, because a quiet network has no blocks.
- **Whoever schedules pays, not whoever is called.**
- **No condition that is checked for free**, like "when the price falls below". Every node would work for that all the time. A job can look every hour, and end early if there is nothing to do.
- **No highest fee.** The deposit is the limit.

## Effect on what exists

A quiet network makes a block when a job is due.

## Security

| Danger | Answer |
|---|---|
| A target that costs more than was paid | The deposit has to cover the most that is possible before the call |
| Thousands of jobs for the same second | They take 15% of each block, in order. Every job pays for its place |
| A target that schedules or cancels during its call | Allowed, except for its own job. The state is written before the call |
| Tokens or names that belong to the scheduler | Everybody can schedule a call that moves them. Never send any to it |
| Knowing in advance when a call comes | Everybody does. Whoever trades has to expect that others come first |

## Tests

`core/tests/services.rs`: the rhythm, failures and pauses, 100 jobs of one owner in the same second, the largest job in the smallest block, a random mix against a model, and that `run` cannot run out of gas, with the measured cost of each part against the reserves of the contract. With the largest data, a value for a new account and a new slot for the refund, one job costs about 0.74 million gas besides its call, of the 1.6 million that are set aside.
