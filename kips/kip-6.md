---
kip: 6
title: A price for new data, and larger blocks
kind: Chain
status: Last Call
created: 2026-12-25
---

## Summary

Data that every node has to keep forever becomes ten times more expensive. In exchange, the gas limit of a block doubles from 30 to 60 million, because work on the processor was never the real limit.

## Reason

Every node keeps every slot of every contract, and phones do too. With the prices of Ethereum, one new slot costs 22,100 gas and takes 219 bytes in the database. **For about 216 KISI per day, somebody could add 2.1 GB per day to every browser.** Nobody could follow the network after a few days. Raising the gas limit alone would make this worse.

The [measurements](../docs/BENCHMARK.md#full-blocks-of-everything) show how long the worst possible blocks take, per 30 million gas:

| Device | Worst block | Mostly |
|---|---|---|
| Server | 0.27 s | BLAKE2 |
| Chromium on a computer | 0.97 s | Changing slots, of which 0.71 s are the database of the browser |
| A quarter of a processor | 5.1 s | The same |

Ethereum (EIP-8037) and Tempo (TIP-1000) raise the price of new data for the same reason.

## Rules

Gas is counted as in EIP-8037: gas for **work** and gas for **new data** are separate, but both come out of the same gas limit and cost the same.

| New data | Gas | Before |
|---|---|---|
| A slot that was empty | 220,000 + 7,900 | 20,000 |
| An account that did not exist, also for a plain payment | 250,000 | 0 or 25,000 |
| A contract | 250,000 + 1,000 per byte of code | 32,000 + 200 per byte |

| Work | Gas | Before |
|---|---|---|
| Changing a slot | 7,900 | 2,900 |
| Reading or changing something for the first time in a transaction | 2,100 more, as before | 2,100 |
| A log | 375 + 3,200 per topic + 100 per byte | 375 + 375 + 8 |
| Keccak-256 | 30 + 12 per word of 32 bytes | 30 + 6 |
| SHA-256, RIPEMD-160, exponentiation (`0x05`) and BLAKE2 | Twice the price of Ethereum | |

1. A slot that is filled and emptied in the same transaction gives its gas for new data back.
2. If a call fails, its gas for new data is given back, since nothing is stored.
3. **Work** is limited to 16,777,216 gas per transaction, as before. Gas for new data does not count towards this. So a transaction may have a gas limit up to that of a block, and a contract of 24 KB can still be deployed.
4. A block has a gas limit of 60 million. The target for the base fee stays at 15 million. The price per byte of a transaction stays at 300, and a block at 100 KB.

An account exists if it has a balance, a nonce or code.

## Decisions

- **1,000 gas per byte.** Then blocks at the target add 216 MB per day at most. Whoever fills them further raises the base fee by up to 37.5% with every block, which nobody can afford for long.
- **60 million, and slow things cost twice as much.** So the worst block takes as long as before on every device: 0.30 s instead of 0.27 on a server. Nobody who can follow the network today loses that. Ordinary contracts and new data get the additional room.
- **Not 200 million yet.** Then the worst block would take 1 second on a server and about 3 in a browser on a computer, and a slot has 6. More is possible once browsers write [fewer records](../docs/BENCHMARK.md#what-a-browser-really-writes) for each block.
- **The target stays.** The base fee should rise as soon as blocks are used more than half of what a cheap server can do for a long time.
- **Logs cost more**, because servers with the whole history keep them. With the old price, one could write 25 GB per day.
- **Slots that are given up are not paid back later.** That invites people to store things only to sell the gas.

## Effect on what exists

- Paying somebody who already has KISI costs the same as before. Paying a **new** address costs 250,000 gas more, about 0.00025 KISI at the lowest price.
- Contracts that forward a fixed amount of gas to a call that fills a new slot will fail. Contracts written with a current version of OpenZeppelin forward all of it.
- Moving tokens to somebody who never had any costs about 200,000 gas more.
- Balances, addresses and code do not change.

## Security

What stays possible: about 0.3 seconds of work per block on a server, and 2 to 3 seconds in a browser, as before. Most of that is its database, which writes [too many records](../docs/BENCHMARK.md#what-a-browser-really-writes). A validator with a tenth of a processor cannot keep up with the worst blocks, and could not before either. See the recommendation in `docs/BENCHMARK.md`.

## Tests

`core/tests/extended.rs`: `new_data_has_its_own_price`, `a_new_account_has_its_price_everywhere`, `the_largest_contract_still_fits`, `a_batch_has_no_more_time_than_one_call`. `kisinode speed` and the page `/bench` measure whole blocks.
