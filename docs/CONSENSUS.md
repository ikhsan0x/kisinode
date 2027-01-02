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
- Appointed validators that an upgrade has replaced prove nothing about later blocks. A certificate counts only if it comes from the appointed list in force for the block after the tip or from a later one, and once validators are elected, from no appointed list at all.
- A node that is far behind does not know the validators of the newest block yet, because they were elected in a block that it does not have. Such a claim is only a hint to start downloading: a node never counts as behind because of it, and goes on proposing, checking in and passing on news. Only proven blocks do that. A claim of a block that cannot exist yet, since each block has a slot of its own, ends the connection.

| Validators | Size of a certificate |
|---|---|
| 1 | 2.4 KB |
| 4 | 7.3 KB |
| 32 | 53 KB |

## Rules that can be updated

- The first rules are in the genesis. Later changes are in a list of **upgrades**, each with the slot from which it applies. The list is not a part of the genesis hash, so adding to it does not make a new network.
- `version` in a header is 1 plus the number of upgrades that apply in the slot of that block. Bit 16 is set in addition once there are random numbers ([KIP-4](../kips/kip-4.md)), and then the header ends with 64 more bytes. A node that sees a block **with a certificate** and a version that it does not know can tell that it is the one that is outdated. It stops proposing, and tells its owner to update the program (on the website: to load the page again). A proposal alone is not enough proof. Nodes with other rules are disconnected, but not blocked.
- The upgrades of the public network are in `web/static/network.json`, which is also built into the program. Other networks use `upgrades.json` in their data folder.
- Nodes can be updated one by one before that slot, because upgrades that do not apply yet change nothing.
- The length of a slot cannot change, because all times are calculated from it.
- An upgrade can also replace the list of validators, until the first election by stake. The new list applies from the block whose **parent** is in the slot of the upgrade or later.

The simulations of `chain/tests/network.rs` run a second time with the rules of [KIP-20](../kips/kip-20.md), in `chain/tests/network_revised.rs`. One of them passes the slot of that upgrade with a validator that still has the old program.

An example of the list:

```json
[
  { "slot": 120000, "rules": { "slot_seconds": 6, "max_block_len": 100000, "...": "all rules are written in full" } },
  { "slot": 150000, "validators": ["01dfe6b5...", "01a2c3d4..."] }
]
```

## How it is tested

- **Trying everything** (`consensus/src/exhaustive.rs`): 4 validators of which 1 cheats, with equal and unequal weights, messages that arrive in any order or never, and honest validators that crash and come back with a clock that goes backwards. That makes millions of different states, and none of them has two final blocks. The search was also shown to find bugs: ignoring locks, accepting old polkas, forgetting votes in a crash, voting in old slots, and accepting a weight of exactly 2/3 were all noticed. After changing the rules, also run `cargo test -p kisi-consensus -- --ignored`.
- **Simulated networks** (`chain/tests/network.rs`): real blocks and signatures, links that break at random, split networks, all validators crashing at the worst moment, validators that join and leave, and one validator key running on two machines, or in three browsers. Also former validators with a false history, false snapshots, and snapshots over connections that never last.
- **Old states** (`node/tests/store.rs`): both storages go through random histories, and have to keep exactly what a snapshot needs, and nothing else.
- **Real programs** (`node/tests/cli.rs`, `web/tests/browsers.js`): four processes, of which one is killed and comes back.

## How votes spread

- A node sends its **own** proposals and votes to all servers that it is connected to.
- It only offers those of **others** by their hash, once every 0.1 seconds, and sends them when asked. If whoever has offered something does not answer within one second, somebody else is asked. Each peer can make a node wait for 256 of them at most, so nobody can take the room of the others. With 7 validators that are all connected, one block takes 91 deliveries of votes, and the minimum is 84.
- A node that passes on a proposal remembers its content until the next one, even if it turns out to be wrong. Otherwise a proposer that cheats could make honest validators believe that the others do not answer.
- Offers exist since version 4 of the protocol. Nodes of version 3 refuse any other version number, so version 4 is hidden in the last four bytes of the node id in the first message.

## New nodes

Certificates prove everything to somebody who was there all the time. A node that was never connected has a problem: whoever could vote in the past, but has taken the stake back since, can sign another history without losing anything. It would look just as real. No blockchain with stakes can solve this from the inside. It takes one piece of information from somebody whom the user trusts anyway.

**A checkpoint** is the height and the id of one block, such as `1200:9f86d0...`. A node with a checkpoint only accepts a chain with this block in it. Until it has reached the block, it says that it is catching up, does not vote, and does not call anything final.

| Who | Where the checkpoint comes from |
|---|---|
| Browser | `/api/checkpoint` of the website, which also delivers the program. Two nodes with separate copies of the chain have to agree on it (`web/worker/checkpoint.ts`). If they do not answer, the one in `network.json` |
| Server | The one that is built into the program, or `--checkpoint HEIGHT:ID`, for example from [KisiScan](https://kisiscan.kevincode.space/checkpoint) |

A checkpoint is good for **5 days** (5/7 of the time that withdrawing takes, `trusted_slots`). Everybody who could vote back then still has a stake that can be punished, with two days left to notice and report a false history. As a mere condition ("this block has to be there") it never gets too old.

**A snapshot** is the whole state after one block. With a checkpoint, a node can start there and skip everything before:

- Every node keeps the state after the first block of every sixth period (six hours). Servers keep the last 30, browsers the last 2. A checkpoint is always one of these blocks.
- The state is cut into parts of at most 100 KB by the first bits of the keys. An *outline* has the hashes of all parts, which together give the `state_root` in the header of the checkpoint. So **every part is checked the moment it arrives**, and somebody who sends nonsense is disconnected. The same state can be cut in more than one way, so the outline and the parts come from one node at a time, and only that node is blamed if they do not fit. If it leaves, another one is asked for its outline. Parts that have arrived are kept if the new outline is the same. With more than 2,048 parts, the outline would not fit into one message. So a part grows if somebody chooses many storage slots whose keys start with the same bits. If it does not fit into one message anymore, it arrives in pieces of 200 KB, which are checked together.
- When everything is there, the node builds the tree again, compares its root once more, and replaces its data in one step. From then on it checks every block completely, like all others.
- An outline names a lone entry in full. With only its hash, somebody could pass off a whole branch as one entry, and honest parts would then look wrong.
- It works up to a state of about 200 MB. After that, the outline needs another level.

| | Checks everything | Starts with a snapshot |
|---|---|---|
| Server | By default, because the network needs nodes with the whole history | With `--snapshot`, and only in a new folder. It cannot tell others about older blocks |
| Browser | If it lacks at most 1,000 blocks, which is what it keeps anyway | If it lacks more |

Four things that are easy to get wrong:

- **Voting.** Neither a new folder nor a snapshot knows what a key has voted for elsewhere. A server that has never voted listens for one and a half periods first, even if it is restarted in between. A browser forgets its claim ([STAKING.md](STAKING.md#validators-in-browsers)), because it did not see who checked in during the blocks that it has skipped.
- **Being on a false chain already.** If a node has not reached its checkpoint, and three others have different blocks, or nothing new comes for two minutes, then what it has is probably false. A browser throws it away and starts with the snapshot. A server says so, and leaves the decision to its owner.
- **Nobody has the snapshot.** After 15 seconds, the node checks the blocks instead.
- **Own history.** A wallet that starts with a snapshot has the right balance, but does not know older transactions. It says so, and links to KisiScan.

A server that was off for more than 5 days, and gets no newer checkpoint, prints a warning and goes on. That is a decision: otherwise a network whose validators were all off for a week could never start again by itself.

These messages exist since version 5 of the protocol. Nodes of older versions are never asked.

## Private transactions

Somebody can ask a server to show a transaction to validators only ([KIP-21](../kips/kip-21.md)). `Mempool` marks these, and hides them together with everything of the same sender that comes after them. The message `Private` exists since version 6. **It only goes to nodes that the sender has called itself**, because every node can say in its `Hello` that it wants votes.

## What is missing

- **Light nodes** that only follow headers and certificates. Browsers check everything, which is safer, and cheap as long as there are few blocks. The Android app will need them ([PLAN.md](PLAN.md#how-light-nodes-stay-light)).
