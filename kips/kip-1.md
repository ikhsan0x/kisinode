---
kip: 1
title: Purpose and process
kind: Process
status: Final
created: 2026-12-25
---

## Summary

A KIP (Kisinode Improvement Proposal) describes one change that others have to agree with, before it is built into the network. This one explains which changes need a KIP, and what happens to it.

## Which changes need one

| Kind | Content | Example |
|---|---|---|
| Chain | Everything that decides whether a block is valid, or what a transaction does | Gas prices, new kinds of transactions, votes, stakes |
| Interface | What programs outside of this repository rely on | RPC methods, how a website talks to the wallet, token standards |
| Process | How we work | This document |

Corrections that change no rule, new pages of the website, faster code and better texts do not need one.

An urgent fix of a security problem may come first and its KIP later, once every validator has the fix. Report such problems to the owner of the repository in private, not in an issue.

## States

```
Draft -> Review -> Last Call -> Final
   \________\__________\______-> Withdrawn
```

| State | Meaning | Goes on when |
|---|---|---|
| Draft | An idea with enough details to discuss | All parts of the template are filled in |
| Review | Anybody is asked to find mistakes. The rules may still change | There is code, and its tests pass |
| Last Call | At least 7 days, or 24 hours while the network is only a test | Nobody has found a reason against it |
| Final | Active on the public network. Only corrections of the text are allowed | |
| Withdrawn | Will not happen. The text stays, with the reason | |

A Final KIP is never rewritten. A new one replaces it, and both name each other.

## From a KIP to the network

1. A Chain KIP names the entry in `upgrades` of `web/static/network.json` that activates it. Several KIPs can share one.
2. The new program is on every validator before that slot, at least 24 hours ahead.
3. The KIP becomes Final when the first block after that slot is final, and lists its number.

A node that does not know an upgrade stops there instead of following other rules. So nothing changes for somebody who has not agreed.

## Who decides

For now, the owner of the repository. Validators agree by installing the new program: without more than 2/3 of the stake, the chain does not go on after the slot of an upgrade. Votes by stake are an idea for a later KIP.

## Numbers and files

The next free number is given when a draft is accepted. The file is `kips/kip-<number>.md`, in English, and every KIP is public domain ([CC0](https://creativecommons.org/publicdomain/zero/1.0/)).

Code and tests name the KIP that they follow wherever the reason is not obvious.
