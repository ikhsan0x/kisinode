# Consensus

How validators agree on blocks.

| Code | Content |
|---|---|
| `core/src/consensus.rs`, `core/src/validators.rs` | Votes, proposals, certificates, and the list of validators |
| `consensus/` | When to vote, and when a block is final. No clock, network or storage |
| `chain/src/round.rs` | Connects these decisions with blocks and the disk |
| `net/src/engine.rs` | Spreads proposals, votes and final blocks |

## Promises

- **Safe:** as long as cheaters hold less than 1/3 of the votes, there are never two final blocks at the same height. That holds even if messages are late or lost, or the network is split.
- **Live:** as long as the owners of more than 2/3 of the votes are online and messages arrive within one slot (6 seconds), transactions get into blocks.
- If the owners of 1/3 of the votes or more are offline, the chain **stops**, and goes on by itself once they are back. It never forks.

The size of a vote follows the stake ([STAKING.md](STAKING.md)). Validators from the genesis or an upgrade have one vote each. If all votes are equal:

| Validators | Votes needed | May be offline |
|---|---|---|
| 1 | 1 | 0 |
| 3 | 3 | 0 |
| 4 | 3 | 1 |
| 7 | 5 | 2 |
| 32 | 22 | 10 |

If they differ, their weight counts: one validator with 40% of the stake stops the chain when it goes offline, and ten small ones with 20% together do not.

In this document, "2/3 of the validators" always means 2/3 of the weight.

### Why blocks are only made when there are transactions

A block is final because of the votes on it, not because of the blocks after it. So more blocks would not make the chain any safer. They would only cost something: with a certificate of 7.3 KB for every slot, empty blocks add 105 MB per day with 4 validators, and about 380 MB with 16.

Validators check in once per period ([STAKING.md](STAKING.md#checking-in)), so a chain that works has a few blocks every hour. If there is none for about one and a half hours, it has stopped.

Contracts must not use the number of blocks to measure time. `block.timestamp` is right, because it follows the slots.

## Words

- **Height:** number of the block that is being decided, one more than the last final block.
- **Slot:** 6 seconds by the clock. One slot is one round of votes. One height can take several slots.
- **Polka:** more than 2/3 *prevotes* for the same block in the same slot.
- **Certificate:** more than 2/3 *precommits* for the same block in the same slot. A block with a certificate is final.

## One height, step by step

1. **Propose.** Every slot is the turn of one validator: number `s mod n` for appointed validators, or by hash and weight for elected ones. If it has ever seen a polka at this height, it **must** propose that block again, together with the polka. Otherwise it builds a new block. Without transactions, it stays silent. It may propose until the middle of the slot, so that transactions which arrive meanwhile do not have to wait for the next one, and there is enough time left to vote.
2. **Prevote.** Every validator checks the proposal by running all of its transactions, and then gives one prevote if one of these is true:
   - it is not locked, or locked on the same block
   - the proposal brings a polka from slot `r`, and its lock is not newer than `r`
3. **Lock and precommit.** A validator that sees a polka in the current slot locks on that block, and gives one precommit.
4. **Final.** Precommits of more than 2/3 of the validators in one slot are a certificate. The block is stored with it, locks are released, and the height goes up.

The rules for locks are those of Tendermint ([arXiv 1807.04938](https://arxiv.org/abs/1807.04938)). Three things are different on purpose:

- **Rounds follow the clock** instead of timers that grow. All validators agree on the slot already, so they need not wait for each other to change rounds.
- **There are no empty votes.** In Tendermint they only make rounds change faster. With signatures of 2.4 KB they are too expensive, and a quiet network sends nothing.
- **A repeated proposal brings its proof.** The polka comes with the proposal, so nothing depends on old votes that may never have arrived. The block itself does not change: its slot and proposer stay those of the first time.

### Why this is safe

Suppose that block A is final in slot `s`. Then more than 2/3 of the validators have locked on A in `s`. A polka for another block B in a later slot needs more than 2/3 prevotes, so at least one honest validator must be locked on A **and** prevote for B. It may only do that if it sees a polka for B between `s` and that slot, which needs the same violation earlier. None of them can be the first, so there never is a polka for B.

This proof needs two things, and the code guards both:

- Honest validators give at most **one prevote and one precommit per slot**, and never for an older slot. Votes and locks are written to the disk before they are sent, so a crash does not make anybody forget them. The block of a lock is stored too: if all validators crash at the same moment, nobody else has it.
- All slots of one height use **the same list of validators**. It comes from the state after the parent block, not from the current slot.

## What is signed

| Message | FIPS 204 context | Content |
|---|---|---|
| Proposal | `KISI-v1/block` | Hash of the genesis, height, slot, block id, slot of the polka |
| Prevote | `KISI-v1/prevote` | Hash of the genesis, height, slot, block id |
| Precommit | `KISI-v1/precommit` | Hash of the genesis, height, slot, block id |

- The hash of the genesis keeps votes of one test network from being used on another one with the same keys.
- Blocks have no signature of their own. The certificate proves that the validators have accepted them, including who built them.

## Certificates

- A certificate has a slot and a list of pairs (number of the validator, signature), sorted, without repetition, and with **none too many**: without any one of them, the weight would not be enough. So nobody can blow up its size.
- Headers contain a fingerprint of the list of validators (`validators_root`).
- One certificate proves all blocks before it, because every header contains the id of its parent. Nodes only keep the certificate of the newest block, of every 16th height, and of **the last block of every list of validators**, plus the numbers of the signers of all blocks.
- A node that catches up asks for blocks up to the next multiple of 16, or until the list of validators changes. Headers and the certificate come first, and are checked **before** any block is run.
- A node that is far behind does not know the validators of the newest block yet, because they were elected in a block that it does not have. Such a claim is only a hint to start downloading. Validators do not stop proposing because of it, unless it comes from somebody who has already sent a correct block.

| Validators | Size of a certificate |
|---|---|
| 1 | 2.4 KB |
| 4 | 7.3 KB |
| 32 | 53 KB |

## Rules that can be updated

- The first rules are in the genesis. Later changes are in a list of **upgrades**, each with the slot from which it applies. The list is not a part of the genesis hash, so adding to it does not make a new network.
- `version` in a header is 1 plus the number of upgrades that apply in the slot of that block. A node that sees a block **with a certificate** and a version that it does not know can tell that it is the one that is outdated. It stops proposing, and tells its owner to update the program (on the website: to load the page again). A proposal alone is not enough proof. Nodes with other rules are disconnected, but not blocked.
- The upgrades of the public network are in `web/static/network.json`, which is also built into the program. Other networks use `upgrades.json` in their data folder.
- Nodes can be updated one by one before that slot, because upgrades that do not apply yet change nothing.
- The length of a slot cannot change, because all times are calculated from it.
- An upgrade can also replace the list of validators, until the first election by stake. The new list applies from the block whose **parent** is in the slot of the upgrade or later.

An example of the list:

```json
[
  { "slot": 120000, "rules": { "slot_seconds": 6, "max_block_len": 100000, "...": "all rules are written in full" } },
  { "slot": 150000, "validators": ["01dfe6b5...", "01a2c3d4..."] }
]
```

## How it is tested

- **Trying everything** (`consensus/src/exhaustive.rs`): 4 validators of which 1 cheats, with equal and unequal weights, messages that arrive in any order or never, and honest validators that crash and come back with a clock that goes backwards. That makes millions of different states, and none of them has two final blocks. The search was also shown to find bugs: ignoring locks, accepting old polkas, forgetting votes in a crash, voting in old slots, and accepting a weight of exactly 2/3 were all noticed. After changing the rules, also run `cargo test -p kisi-consensus -- --ignored`.
- **Simulated networks** (`chain/tests/network.rs`): real blocks and signatures, links that break at random, split networks, all validators crashing at the worst moment, validators that join and leave, and one validator key running on two machines, or in three browsers.
- **Real programs** (`node/tests/cli.rs`, `web/tests/browsers.js`): four processes, of which one is killed and comes back.

## How votes spread

- A node sends its **own** proposals and votes to all servers that it is connected to.
- It only offers those of **others** by their hash, once every 0.1 seconds, and sends them when asked. If whoever has offered something does not answer within one second, somebody else is asked. With 7 validators that are all connected, one block takes 91 deliveries of votes, and the minimum is 84.
- A node that passes on a proposal remembers its content until the next one, even if it turns out to be wrong. Otherwise a proposer that cheats could make honest validators believe that the others do not answer.
- Offers exist since version 4 of the protocol. Nodes of version 3 refuse any other version number, so version 4 is hidden in the last four bytes of the node id in the first message.

## What is missing

- **Validators in browsers.** They have to be sure that a vote is on the disk before they send it.
- **Snapshots.** New nodes still check all blocks from the beginning.
