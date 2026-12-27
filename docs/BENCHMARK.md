# Benchmarks

Step 0 of the [plan](PLAN.md). **Status: not finished.** Three phones were measured, and all are fast enough for signatures and contracts. With the [new storage in browsers](#one-record-per-step), one of them follows [three times more](#with-the-new-storage-on-a-phone) than a block may hold. A cheap phone is still missing.

## How to measure a phone

**Browser.** Open <https://kisinode.kevincode.space/bench>, press Start, wait until it is done, and copy the results. That takes 1 to 4 minutes.

**Native.** Download the artifact `kisi-bench-<abi>` from GitHub Actions. Then, with the phone connected by USB:

```bash
adb push kisi-bench /data/local/tmp/
adb shell chmod +x /data/local/tmp/kisi-bench
adb shell /data/local/tmp/kisi-bench
```

Turn off battery saving, and measure while the phone is cool.

## Results on phones

Medians in milliseconds, one line per device.

| Device | How | Sign | Check 1 block | Proof of finality |
|---|---|---|---|---|
| Phone A: model not noted yet, 6 cores, 8 GB, Android 17 | Browser (Chrome 159) | 0.54 | 4.5 | 1.6 |
| Phone B: Samsung Galaxy S25 Edge, 8 cores, Android 17 | Browser (Chrome 159) | 0.54 | 4.3 | 2.6 |
| Phone C: iQOO 12, 8 cores, 8 GB, Android 17 | Browser (Chrome 159) | 1.03 | 8.0 | 2.8 |
| Cheap phone | Browser | | | |
| Cheap phone | Native | | | |

Compared with the limits below, phone A signs 370 times faster, checks a block 130 times faster, and a proof 190 times faster. Median and p95 are almost the same (4.55 and 4.58 ms for one block), so the result is stable.

Proposed limits for a cheap phone:

| What | Limit | Reason |
|---|---|---|
| Checking 1 full block (39 transactions) | 600 ms | 10% of a slot of 6 seconds |
| Checking a proof of finality (22 votes) | 300 ms | Light nodes do it every 10 minutes |
| Signing | 200 ms | Not noticed when pressing Send |

## Results on a server

Cloud container, Intel Xeon 2.10 GHz, 4 vCPU, December 23, 2026. **Others share this machine**, and the same measurement can differ by a factor of 2 between runs. Use it to compare settings, not to guess the speed of a phone.

Native (median and range of 3 runs, ms):

| Operation | `opt-level = 3` | `opt-level = "z"` |
|---|---|---|
| Make a key | 0.11 (0.10-0.13) | 0.59 (0.55-0.66) |
| Sign | 0.41 (0.35-0.44) | 1.2 (1.0-1.3) |
| Verify, new key | 0.12 (0.08-0.12) | 0.42 (0.33-0.66) |
| Verify, known key | 0.06 (0.05-0.06) | 0.14 (0.13-0.18) |
| Check 1 block | 4.5 (4.2-4.6) | 17 (13-25) |
| Check a proof of finality | 1.3 (1.0-1.4) | 3.5 (2.0-3.5) |

WASM (V8 in Node 22, three variants taking turns in one process, median and range of 9 runs, ms):

| Operation | `3` | `3` + SIMD | `"z"` |
|---|---|---|---|
| Sign | 0.80 (0.68-1.4) | 0.72 (0.55-0.97) | 2.5 (1.9-3.4) |
| Check 1 block | 8.1 (5.7-9.5) | 7.0 (5.2-8.6) | 18 (17-25) |
| Check a proof of finality | 2.0 (1.7-2.9) | 1.7 (1.3-2.4) | 6.3 (4.5-7.5) |
| Size of the file (gzip) | 141 KB (49 KB) | 160 KB (53 KB) | 82 KB (34 KB) |

The page `/bench` was also run to its end in Chromium 159, with similar numbers.

## A node in the browser

The whole web app in Chromium 159, same container, December 24, 2026. A new node catches up through a WebSocket from a server on the same machine.

| What | Before | After |
|---|---|---|
| Catching up 1,500 blocks, 12,000 transactions | 19.5 seconds | 6.5 seconds |
| Opening it again afterwards | 2.4 seconds | 0.9 seconds |
| CPU while idle, whole browser | 2.6% of one core | 1.6% of one core |

- What was wrong: the history was put together again for every block, the page was told about every message, and the state of 1,000 blocks was stored. Now the history is only put together when it changes, the page is told at most 5 times per second, and browsers keep the state of 100 blocks.
- Most of the remaining time goes into checking signatures: about 0.3 ms per transaction.
- The WASM file has 1 MB, or 272 KB after Brotli compression. `wasm-opt` saves only 0.1% after compression, so it is not used.
- The explorer with its statistics adds nothing to that: catching up the same chain takes 5.8 seconds, and the page of the validators opens in 61 ms with 697 blocks stored.
- A validator on a server uses about 8 MB of memory while idle. The peak is 70 MB, when the wallet is opened.

## A whole network

`kisinode bench` on a local network of two nodes (a validator and one that passes everything on), slots of 1 second, December 24, 2026. 300 addresses, 3 times there and back, 1,800 transactions.

| Direction | Transactions per block | Blocks | Confirmation (median) |
|---|---|---|---|
| To new addresses | 38 | 8 | 1.2-1.9 slots |
| Back, first transaction with a public key | 25 | 12 | 6.7 slots |
| Back, later ones | 38 | 8 | 3.9 slots |

All blocks were full, so the size of blocks is the limit. With slots of 6 seconds, that is 6.3 TPS. The computer itself signs about 2,500 and checks about 1,800 transactions per second.

### Four validators

Local network, slots of 2 seconds, December 24, 2026. 120 addresses, there and back once, 240 transactions. Meanwhile validators 2, 3 and 4 were killed one after the other (`kill -9`) and started again 3 seconds later.

| Direction | Transactions per block | Blocks | Confirmation (median) |
|---|---|---|---|
| To new addresses | 6, then 38 | 4 | 1 slot |
| Back, with public keys | 25 | 5 | 3 slots |

- No slot was wasted, and all four ended at the same block.
- In simulations with a delay of 20-200 ms per message, a transaction is final on all nodes in less than 1.5 seconds if it is the turn of a validator that works.

### The real network

December 24, 2026, 4 validators in Singapore, the western USA, Amsterdam and Western Europe (Northflank, 0.1 vCPU). Transactions were sent one by one from a computer outside of that network.

| Situation | Transactions | Final after a block could be proposed | Final after sending |
|---|---|---|---|
| All four running | 7 | 0.3-0.6 seconds | 0.5-4.0 seconds |
| Northflank turned off | 5 | 0.4-0.8 seconds | 0.8-9.7 seconds |
| Northflank just back | 5 | 0.3-0.7 seconds | 0.7-3.9 seconds |

- The last column depends on the moment of sending: in the second half of a slot, a transaction waits for the next one. If a validator is offline, its turn is missed, which can add 6 seconds.
- New blocks reach all four validators within 0.5 seconds of each other.
- Northflank was back 13 seconds after it was started, then took the 5 blocks it had missed at once, and voted again. 0.1 vCPU is enough for small blocks. Full blocks were not measured there yet.
- Each validator uses about 3 MB of memory while the network is quiet.
- **Rolling update.** All four validators were replaced with a new version, one after the other, while 89 transactions were sent in a row. All of them became final: 0.7 seconds in the median, and 6.7 seconds after sending at most. Every validator was gone for 3-6 seconds on Railway and 24 seconds on Northflank, then went on from its last block.

### Contracts on the real network

December 25, 2026, after the upgrade in slot 2498. The four validators were updated one by one 33-70 minutes before, and 8 of 8 transactions in between became final.

| What was done | Result |
|---|---|
| First block after the upgrade | Block 124, 23 minutes later, because the network was quiet. It accepted a contract right away |
| Creating a token on the website, with a new wallet | Final 3.4 seconds after pressing, for about 0.003 KISI |
| Sending the token on the website | Final after 3.9 seconds |
| `viem` and `ethers` through `rpc.kevincode.space` | Read names, balances, events and receipts. One request takes about 0.5 seconds |
| 6 heavy calls in a row (14 million gas) | 6 blocks in 6 consecutive slots, and no turn was missed |
| 100 endless calls to the RPC at once | 25 ran, 75 were refused by the rate limit within 3.8 seconds |

The validator at Northflank (0.1 vCPU) proposed and accepted these blocks of 14 million gas too. What full blocks would take there is [below](#full-blocks-of-everything).

## Full blocks of contracts

Time for one block with 30 million gas that only calls one function, December 24, 2026. Same server as above, and Chromium 159 on that machine.

| Function | Prices of Ethereum: server | Prices of Ethereum: browser | Prices of Kisinode: server | Prices of Kisinode: browser |
|---|---|---|---|---|
| `ecrecover` | **2,078 ms** | **6,462 ms** | 103 ms | about 320 ms |
| P-256 | 1,317 ms | 6,604 ms | Does not exist | |
| BLS12-381 | 443-881 ms | 2,025-4,914 ms | Does not exist | |
| BN254 add | 678 ms | 3,424 ms | about 100 ms | about 510 ms |
| BN254 multiply | 427 ms | 3,008 ms | 93 ms | about 600 ms |
| BN254 pairing | 422 ms | 2,219 ms | 98 ms | about 530 ms |
| ML-DSA-44 | | | 80 ms | |
| SHA-256 | 433 ms | 473 ms | Same | Same |
| BLAKE2 | 371 ms | 670 ms | Same | Same |
| Exponentiation | 162 ms | 738 ms | Same | Same |

- The numbers for browsers with the prices of Kisinode are calculated from the time per call, not measured again.
- A slot has 6 seconds. With the prices of Ethereum, one cheap block could make browsers fall behind and small validators vote too late.
- WASM grew from 458 KB to 907 KB (gzip) because of `revm`.

## Full blocks of everything

December 25, 2026. `kisinode speed` and the page `/bench` run the same 31 kinds of blocks (`bench/src/blocks.rs`), each doing as much of one thing as its gas allows. This is the time to check and store one block with 30 million gas, for the slowest kinds. The rest is faster.

| What the block does | Server | Server, 0.1 vCPU | Chromium | Chromium, 0.25 CPU for the whole browser |
|---|---|---|---|---|
| Changing storage slots | 0.18 s | 1.8 s | **0.97 s**, of which 0.71 s for the disk | **5.1 s**, of which 4.1 s for the disk |
| Clearing storage slots | 0.19 s | 2.3 s | 0.84 s | 4.5 s |
| Keccak-256 of long texts | 0.25 s | **2.4 s** | 0.34 s | 1.5 s |
| BLAKE2 | **0.27 s** | about 3 s | 0.29 s | 1.2 s |
| Exponentiation with short numbers | 0.10 s | 1.0 s | 0.29 s | 1.0 s |
| Contracts that only create others | 0.11 s | 1.0 s | 0.25 s | 1.5 s |
| New storage slots | 0.02 s | 0.4 s | 0.17 s | 0.9 s |
| 38 transfers | 0.01 s | 0.1 s | 0.01 s | 0.01 s |

- Server: Intel Xeon 2.30 GHz with SHA extensions, SQLite. The slow ones got a fixed share of its time (`cpu.cfs_quota_us`). Chromium 159 ran on the same machine.
- **The validator at Northflank** has 0.1 vCPU. Two of these blocks were tried there through `eth_call`: Keccak-256 takes 2.8 seconds and BLAKE2 3.2. So it already votes too late for the worst blocks of today. The other three validators go on without it.
- **In a browser, the disk is the slowest part.** Every changed slot rewrites about four records in IndexedDB. Writing one record per block instead would make this 10 to 50 times faster. The node does this now, see [One record per step](#one-record-per-step). The times here are from before.
- Time grows evenly with the gas.

### What really limits the network: data that everybody keeps

| What the block does | The state grows by | Results and events |
|---|---|---|
| New storage slots | 297 KB (219 bytes per slot) | |
| Contracts that only create others | 180 KB (211 bytes per contract) | |
| Code of contracts | 140 KB | |
| Transfers to new addresses | 10 KB (270 bytes per account) | 1 KB |
| Events | | **3,538 KB** |

With the prices of Ethereum, somebody who fills half of every block pays 216 KISI per day. That is enough for **2.1 GB of new state per day** in every browser, or 25 GB of events on every server. A snapshot can hold about 200 MB. So the prices of new data have to rise before the gas limit does ([KIP-6](../kips/kip-6.md)).

### With the rules since block 286

December 26, 2026, on the same server. Blocks have **60 million** gas here, and the prices are those of [KIP-6](../kips/kip-6.md). `kisinode speed` measures this since then.

| What the block does | Check and store | 30 million at the old prices |
|---|---|---|
| Keccak-256 of long texts | **0.30 s** | 0.25 s |
| BLAKE2 | 0.27 s | 0.27 s |
| Keccak-256 of short texts | 0.25 s | |
| Clearing storage slots | 0.21 s | 0.19 s |
| Changing storage slots | 0.20 s | 0.18 s |
| 180 payments in sessions | 0.07 s | |
| 38 transfers | 0.01 s | 0.01 s |

So a block may hold twice as much, and the slowest one still takes as long as before. **New data went down**: one block adds 58 KB of slots instead of 297, and 0.6 MB of events instead of 3.5.

### On a phone and a computer of a user

December 26, 2026, with the page `/bench` in Chrome 159 and the rules of KIP-6. The page fills a sixth of a block, and these are the times for a full one with 60 million gas, sorted by the phone.

| What the block does | Galaxy S25 Edge | of which the disk | Computer, 20 cores, Windows | of which the disk |
|---|---|---|---|---|
| Changing storage slots | **1.32 s** | 1.11 s | 0.78 s | 0.64 s |
| Clearing storage slots | 1.20 s | 0.94 s | **0.79 s** | 0.63 s |
| Multiplying modulo a number | 0.64 s | 0.03 s | 0.32 s | 0.01 s |
| Keccak-256 of short texts | 0.47 s | 0.02 s | 0.31 s | 0.01 s |
| BN254 multiply | 0.40 s | 0.01 s | 0.36 s | 0.01 s |
| 180 payments in sessions | 0.11 s | 0.01 s | 0.08 s | less than 0.01 s |
| 38 transfers | 0.04 s | 0.03 s | 0.01 s | 0.01 s |

- **The processor is fast enough**, also for much slower phones: without the disk, every block takes less than 0.7 seconds on the Galaxy.
- **The disk is counted too low here.** The page says that the phone manages 90 million gas and the computer 151 million, but it leaves out more than half of the records. See the next section.
- **The upgrade does not make that worse.** Changing a slot costs 10,000 gas instead of 5,000, so a block with 60 million changes as many slots as one with 30 million does today.
- The disk takes about 80% of the time for the two worst blocks. So the next step for phones is to write fewer records into IndexedDB, not to lower the gas limit.

### With the new storage, on a phone

December 27, 2026, on an iQOO 12, a fast phone of 2023, with Chrome 159. By now `/bench` writes the [log of the real node](#one-record-per-step), so nothing is left out. The times are for a full block with 60 million gas, calculated from a sixth of one.

| What the block does | All | of which the disk |
|---|---|---|
| Multiplying modulo a number | **0.56 s** | 0.01 s |
| BN254 multiply | 0.53 s | 0.01 s |
| Clearing storage slots | 0.52 s | 0.09 s |
| Changing storage slots | 0.49 s | 0.16 s |
| 180 payments in sessions | 0.20 s | 0.01 s |
| 38 transfers | 0.02 s | 0.01 s |

- **The phone can follow blocks with 215 million gas**, and they have 60. A validator has 2 seconds to check a block.
- **The disk does not decide anymore.** Now the slowest blocks are those that only compute.
- It is another phone than the one above, so the two tables do not show how much the new storage gains. That was measured on one computer, see below.

### What a browser really writes

December 26, 2026, Chromium 159 on the server, with a database on its disk. The blocks change storage slots, and what the node stores for them (`RecentStore::take_changes`) was recorded and written again in three ways.

`/bench` only writes new values and tree nodes. The node also writes a marker for everything that was replaced, and deletes the old versions and their markers 100 blocks later. For one block with 60 million gas in an almost empty database:

| What is written | Operations | Time |
|---|---|---|
| Only what `/bench` counts | 16,500 | 0.86 s |
| All that the node writes | 33,000 | 2.0 s |
| Deleting it 100 blocks later | 33,000 | 2.7 s |

So the worst block takes about 2.4 times longer to store than the page says. That would be about 2.9 seconds in total on the Galaxy and 1.7 on the computer, instead of 1.3 and 0.8 (calculated, not measured). A validator on the phone would vote too late for it. No table on this page contains the time for deleting old versions.

The same blocks after 110 blocks with 15 million gas each, when the database holds 1 million records with 118 MB:

| | One record per entry, as today | One record per block in IndexedDB | A file (OPFS) |
|---|---|---|---|
| Block with 60 million gas | **2,670 ms** | 12 ms | 1 ms |
| Block with 15 million gas | 1,510 ms | 5 ms | 0.5 ms |
| 38 transfers, plus what is deleted | 890 ms | 3 ms | 0.4 ms |
| A vote, safely on the disk | 1.4 ms | 1.3 ms | 0.4 ms |
| Reading everything when the app is opened | 6,300 ms | 250 ms | 50 ms |

- The number of records decides, not their size. Reading and checking is not affected, because all of the state is in memory while the node runs.
- A quiet network does not notice: 38 transfers take 22 ms in an almost empty database.
- The disk of this server confirms writes faster than a phone does, so the times for votes only compare the three ways. Safari and Firefox were not measured.
- One record per block needs a cleanup from time to time, which writes everything once more. That took 460 ms for 126 MB in IndexedDB.

### One record per step

December 26, 2026, same server and browser. The node now writes each step as one record of a log (`chain/src/journal.rs`). Measured with the recorded blocks from above and the Rust store in WASM, from packing the changes until the transaction is done. The database holds 1 million entries, 127 MB as records. 4 cores, other programs were running.

| | One record per entry, before | One record per step |
|---|---|---|
| Block with 60 million gas, median (slowest) | 2,670 ms | **35 ms** (44) |
| The same, safely on the disk | | 37 ms (41) |
| Block with 15 million gas | 1,510 ms | 18 ms (23) |
| 38 transfers, plus what is deleted | 890 ms | 9 ms (14) |
| Opening, until the Rust store is ready | more than 6,300 ms | **0.7 s**, 0.9 s with a swept log |
| A step of a sweep, slowest | | 64 ms |

- A sweep over the whole store took 19 steps with blocks of 60 million gas and 126 with transfers. It goes on after the page is loaded again.
- Opening such a database needed 184 MB of WASM memory, and the whole tab 470 MB at most.
- Moving over from the old format happens once. With 1 million entries it took 9 s to read and 11 s to write, and the tab needed 2 GB. The chain of the test network is far smaller. The first opening after it took 2.7 s, because the database had just deleted a million entries.
- `/bench` now writes what the node writes after each block, with its deletions and sweeps, so its `disk_ms` is not comparable with the tables above. Phones have not been measured again.

## Validators on servers

December 26, 2026, on the same server. Validators use 8-34 MB of memory and 0.002 processor cores while the network is quiet, and that stays so. The question was the worst block, which a validator with 0.1 vCPU cannot check before the votes are due.

### How to measure

```bash
kisinode speed --cpu --history 20 --only change_slot,clear_slot,hash_short,blake2
```

- `check`, `store` and `votes` are shown apart. `store` includes deleting the versions that nobody needs any more. `votes` are the two that a validator saves before it stores a block, the second one with the whole block.
- `--cpu` counts the time of the processor instead of the clock, so other programs disturb less. Waiting for the disk is then left out.
- `--history N` lets every measured block delete what a block of the same kind wrote `N` blocks before. A node keeps 1,000. This matters: storing changed slots took 81 ms with 3 and 169 ms with 100.
- To have a tenth of a processor, run it in a control group (as root). With cgroup v2, write `10000 100000` into `cpu.max` of a new group, with v1 write `100000` into `cpu.cfs_period_us` and `10000` into `cpu.cfs_quota_us`. Then write the number of the shell into `cgroup.procs` and start the program from it.
- Old and new program took turns, 5 rounds each. The tables have medians.

### What changed

- **One transaction per block** instead of two: deleting old versions happens in the transaction that stores the block, which waits for the disk once. `PRAGMA synchronous=FULL` stays.
- **Calls that run contracts** (`eth_call` and the like) no longer hold the lock of the node while they run, so a slow one does not delay a block or a vote. They read through a second connection, one at a time.

### Results

Milliseconds for a block with 60 million gas, time of the processor, `--history 20`:

| What the block does | Before: check, store, votes | After | Together |
|---|---|---|---|
| Changing storage slots | 192, 130, 3 | 188, 119, 2 | 324 → 310 |
| Clearing storage slots | 215, 154, 4 | 210, 137, 3 | 372 → 348 |
| Keccak-256 of short texts | 300, 1, 2 | 289, 1, 2 | 302 → 292 |
| Keccak-256 of long texts | 296, 1, 2 | 288, 1, 2 | 300 → 292 |
| BLAKE2 | 355, 1, 2 | 355, 1, 2 | 357 → 357 |
| 180 payments in sessions | 84, 8, 2 | 84, 8, 3 | 96 → 93 |
| 38 transfers | 8, 3, 2 | 8, 3, 2 | 14 → 14 |

By the clock, storing changed slots went from 182 to 160 ms (the whole block from 373 to 351), and storing cleared slots from 220 to 178 ms (from 437 to 390). Blocks that only compute did not change, and are not meant to.

With 0.1 vCPU, by the clock, `--history 3`:

| What the block does | Before | After |
|---|---|---|
| Changing storage slots | 3.1 s | 3.3 s |
| Clearing storage slots | 3.4 s | 3.6 s |
| Keccak-256 of short texts | 3.2 s | 3.0 s |
| BLAKE2 | 3.8 s | 3.6 s |
| 38 transfers | 0.2 s | 0.1 s |

**Nothing here is beyond the noise**, since the group only runs for 10 ms in every 100. The worst blocks still take 3 seconds or more, so such a validator still votes too late for them.

Memory while idle did not change: 10-11 MB in use, and 71 MB for a moment while the wallet is opened.

### Tried and left out

| What | Result |
|---|---|
| SQLite: `cache_size` of 8, 16 and 32 MB, `mmap_size`, `temp_store`, 64 cached statements, cached statements for deleting, checkpoints every 4,000 pages, no second index for old versions | With `--history 20`, at most 12% faster storing, within the spread. With 60, all within 5% for the whole block |
| A cache of tree nodes in memory, without a limit | Checking changed slots 220 → 197 ms, reading slots 97 → 91, reading accounts 153 → 152. A small cache would gain less, and hashing blocks nothing |
| Keccak in assembly (`asm-keccak`) | **Slower**: short texts 367 → 550 ms, long texts 400 → 460 |
| `mimalloc` as allocator | Changed slots 333 → 312 ms, short texts 321 → 358, payments in sessions 96 → 105 |
| A build for `x86-64-v3` | BLAKE2 355 → 262 ms, ML-DSA 135 → 110, signatures of accounts 138 → 114. Keccak and storage the same. So the worst block stays nearly as slow, for two builds in one image |
| Optimization guided by a profile | Not tried: the compiler uses LLVM 23, and only the tools of LLVM 18 are installed |
| Validators without the index for explorers | A block full of events with a topic each stored in 2 instead of 39 ms, but it takes only 45 ms altogether. Transfers and payments the same |

## Conclusions so far

1. **`opt-level = 3` for all targets.** In WASM, `"z"` is 2.5-3 times slower and saves only 16 KB after gzip.
2. **No SIMD in WASM.** The median ratio per run is 9-20% faster, but not consistently, and there is plenty of CPU time left.
3. **For transfers, bandwidth is the bottleneck, not the CPU.** On phone A, a full block takes 4.5 ms of the 6,000 ms that there are, which is less than 0.1% of one core. Even a phone that is 100 times slower stays within the limits.
4. **Keep parsed public keys.** Verifying with a known key is about twice as fast, so validators should keep the keys of the others in memory.

## Notes on the method

- Native and browser use the same code (`bench/`).
- Fast operations are measured in groups of at least 10 ms, because browsers round their clock. So p95 applies between groups, not between single operations.
- The time for signing varies by nature: ML-DSA repeats until the result meets its conditions.
