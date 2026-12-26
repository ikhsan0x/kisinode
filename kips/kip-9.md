---
kip: 9
title: What a validator runs on
kind: Interface
status: Last Call
created: 2026-12-26
---

## Summary

Validators tell in their hourly check-in whether they run on a server, in a browser or in the app. Together with the check-ins themselves, everybody can see how reliable a validator is before trusting it with stake.

## Reason

Kisinode wants validators in browsers and on phones, but such a device sleeps, loses its connection, or is closed. People who delegate should know that, because a validator that is not there earns nothing for them. So far only the validator itself knew.

## Rules

A check-in is free, so its `max_fee_per_gas` never moves any money. A validator puts one of these numbers into it, in the smallest unit:

| Number | Runs on |
|---|---|
| 0 | Not told, by programs from before this KIP, or because the account is empty |
| 1 | The program `kisinode`, usually on a server |
| 2 | A browser on a computer |
| 3 | A browser on a phone or a tablet |
| 4 | The app for phones |
| Others | Reserved. Shown like 0 |

For 0, whoever shows it can compare `gas_limit` with the gas that was used. The program always set exactly what is needed. Browsers add a random number below 2^24, so that two devices never send the same check-in.

**Uptime** is the share of periods (hours) in which a check-in of the validator got into a block, counted from its first one. The current period only counts once the validator has checked in. A validator without a check-in cannot vote in the period that follows.

## Decisions

- **No change of the rules of the chain.** Every node has always accepted any price in a check-in, as long as the account could pay it. That is less than 0.0000000001 KISI. A new field would need an upgrade, and an update of all validators, for something that nobody can verify anyway.
- **Not `max_tip_per_gas`**, because a tip must not be above the highest price.
- **In the chain instead of the messages between nodes**, because then the history shows it too, and it is signed.
- **Not the exact model, place or address.** That would help attackers more than delegators.

## Effect on what exists

None. Fees stay zero. Programs that show the highest price of a check-in should leave it out. A waiting check-in is never replaced by another one, whatever the prices are.

## Security

Nobody can check what a validator says about itself. It could call a phone a server. The uptime cannot be faked, because it takes a signature in every hour.

## Tests

`check_ins_tell_what_a_validator_runs_on` in `chain/tests/network.rs`, and `uptime` in the tests of KisiScan.
