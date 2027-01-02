# Kisinode (KISI): plan of the project

Version 3, December 25, 2026.

A post-quantum blockchain for **education**, with nodes that run in web browsers and in an Android app. Not an investment. Numbers about capacity are estimates until [BENCHMARK.md](BENCHMARK.md) has results.

## 0. What has changed

Between the first and the second version:

| Topic | Before | Now | Reason |
|---|---|---|---|
| Decimals | 8 | **18** | In Solidity `1 ether` is always 10^18 units. With 8 decimals that would be 10 billion KISI, ten times the supply |
| Hosting of the website | Railway + Caddy | **Cloudflare Workers** | Static files are free without a limit, on the same platform as signaling |
| The share of 30% | Rewards for active nodes | **Community pool** | Thousands of fake nodes on one machine can fake uptime and relaying |
| Light nodes | Follow every proof of finality | **Proofs when they are needed** | Following all of them takes about 80 MB per day |
| Hash | Open | **SHA3-256** | Related to the hash inside ML-DSA and the EVM |
| Hybrid with Ed25519 | Open | **No** | `sig_type` already allows another algorithm |
| Android service | Foreground service | **Type `specialUse`** | The type `dataSync` is limited to 6 hours in 24 |

Since then:

| Topic | Before | Now | Reason |
|---|---|---|---|
| Finality | Every 10 blocks | **Every block** | Nodes in browsers and the EVM would have to undo blocks |
| Order of the steps | Android app first | **Chain first**, the app last | The chain has to be stable |
| Addresses | Bech32m, 43 characters | **Base58, 37 characters** | Shorter. The old way is still read |
| Language | Indonesian | **English**, with Indonesian as a choice on the website | More people can take part |
| Validators | PCs and servers | **Browsers too** | Asked for by the owner of the project, see section 5 |
| Fees of small payments | 782,700 gas | **186,600 in a session** | One signature allows small ones for a while ([KIP-3](../kips/kip-3.md)) |
| Price of new data | Like Ethereum | **Ten times more** | Everybody has to keep it, phones too ([KIP-6](../kips/kip-6.md)) |

## 1. Goals

- Open the website or the app, and be a node
- Transactions are signed with a post-quantum algorithm
- Light enough for phones, and possible to start without money
- Supports smart contracts in Solidity

Not planned at first: bridges, listing on exchanges, MetaMask, aggregated signatures.

### Limits of the claim "post-quantum"

The signatures of transactions, blocks and votes are post-quantum. These are not, or not certainly:

- **Encryption between nodes is not post-quantum yet.** The released version of `webrtc` uses DTLS 1.2 with plain ECDHE. DTLS 1.3 with X25519MLKEM768 is being worked on upstream, but not released. The data of the chain is public, and signatures guarantee that it is genuine, so this only concerns the privacy of the traffic.
- **Addresses of 20 bytes.** They stay because of the EVM. Their margin against a search for collisions is smaller than that of a hash with 32 bytes.

## 2. Stack

| Part | Choice |
|---|---|
| Core (consensus, validation, cryptography) | Rust: native for Android and servers, WASM for the web |
| Signatures | `ml-dsa` (ML-DSA-44), pinned to an exact version |
| Compared with in tests | `fips204`, vectors of NIST ACVP and Wycheproof |
| Hash | SHA3-256 |
| Encoding | `borsh`, because its bytes are canonical |
| Wallet | `bip39` (24 words), `argon2` (Argon2id), `chacha20poly1305` |
| State tree | `jmt` (Jellyfish Merkle Tree) with SHA3-256 |
| Smart contracts | `revm` and a precompile that verifies ML-DSA |
| Website | SvelteKit 3 (`adapter-static`) |
| Tools for the web | Bun for packages, builds, tests and deployment. No Node.js |
| App | Kotlin, Jetpack Compose, UniFFI, a foreground service of the type `specialUse` |
| P2P | WebRTC data channels, and WSS for servers |
| Hosting of website and signaling | Cloudflare Workers + Durable Objects |
| Relay for NATs | TURN of Cloudflare (the first 1,000 GB per month are free) |
| Storage | Memory + IndexedDB (web), SQLite (Android and servers) |

Notes:

- `ml-dsa` says itself that it **has never been audited independently**. That is the main reason why the project must not hold real value.
- `jmt` uses `digest` 0.10, but `sha3` 0.12 uses 0.11. The trait `SimpleHasher` is written by hand, and `jmt` is wrapped in a trait of ours, so that it can be replaced.
- The API of `webrtc` is not stable, so only the code for connections may use it. The protocol (`net/`) does not know how messages are sent: browsers use `RTCPeerConnection`, servers use WebSockets, and Android uses this crate.
- `webrtc` limits messages to 64 KB by default. Both sides set 256 KB, and the crate `rtc` is pinned to the same version.
- `revm` is used **without any features** on every target, so that native and WASM run the same code.
- IndexedDB is asynchronous, but `core/` is not. Nodes in browsers work in memory, and write the changes of every step in one transaction, packed into one record of a log (`chain/src/journal.rs`). Opening the page applies the records in order. Once the log is more than twice as large as the store, every step also copies a part of it to the end, until everything older can go. If the browser refuses to write, the node stops storing until it is opened again, so that the disk never holds half a step.

### Why ML-DSA-44

ML-DSA-44 has the smallest sizes (signature 2,420 bytes, public key 1,312 bytes), and bandwidth is what limits this chain. ML-DSA-65 would lower the capacity from 38 to about 28 transactions per block, and make votes 35% larger.

What we accept for that:

- The Keystore of Android 17 only supports ML-DSA-65 and 87. A key of 44 is wrapped in an AES key of the Keystore, so it is in the memory of the app for a moment while signing.
- The draft EIP-8051 (precompile for ML-DSA) also only covers 65 and 87. The precompile of Kisinode has an address of its own.
- `sig_type = 2` is reserved for ML-DSA-65.

## 3. Roles of nodes

| Role | Device | Task |
|---|---|---|
| Light node | Web, app | Headers, proofs of finality, wallet |
| Validator | PC, server, browser, later the app | Check, propose and vote |
| Archive and entrance | PC or server | The whole history, and the way into the network |

Nodes in browsers still **check every block completely**, from the first one on, and then keep only the newest state and the last 1,000 blocks. If a browser lacks more than that, it starts with a [snapshot](CONSENSUS.md#new-nodes) instead.

### How light nodes stay light

Planned for the Android app (step 10). Browsers do not need it as long as there are few blocks. With 32 validators, one certificate has 22 votes, about 53 KB. If every slot had a block, taking all of them would use about 760 MB per day. Therefore:

1. Headers are followed **without certificates**. Every header contains the hash of the one before, so one certificate proves all headers behind it.
2. A certificate is fetched every 10 minutes, or right away while the user waits for a transaction.
3. The proof for a change of validators is fetched once per period.

That is about 12 MB per day if the page is always open.

## 4. Parameters

All of these are in the genesis, not in the code. Except for the length of a slot, all of them can change with an [upgrade](CONSENSUS.md#rules-that-can-be-updated), without starting the network again.

| Parameter | Value |
|---|---|
| Slot | 6 seconds |
| Largest block | 100 KB (with the signatures of transactions, without the certificate) |
| Capacity | 38 transfers per block, 6.3 TPS. The first transaction of an account has its public key: about 25 per block |
| Gas limit | 60 million per block, with a target of 15 million, and 30 million before block 286 ([KIP-6](../kips/kip-6.md)). The slowest block takes 0.3 seconds on a server in both cases |
| Price of size | 300 gas per byte (the gas limit divided by the size of a block) |
| Lowest base fee | 10^-9 KISI per gas, so a transfer costs about 0.0008 KISI |
| ML-DSA-44 precompile | 35,000 gas. Others are in [CONTRACTS.md](CONTRACTS.md#built-in-functions) |
| Validators | 16 at most, elected every hour ([STAKING.md](STAKING.md)) |
| Finality | Every block, usually less than 2 seconds after it was proposed |
| Trusted checkpoint | At most 5 days old. Shorter than the 7 days that withdrawing takes |
| Snapshot | Every 6 hours. Servers keep the last 30 |
| Decimals of KISI | 18 |

### Fees

The base fee rises when a block is above the target and falls when it is below, by 1/8 per slot for a block with twice the target or none (like EIP-1559). Two things are different from Ethereum on purpose:

- **Every byte costs gas.** The size of a block is what is scarce on this chain. With the prices of Ethereum, a block full of transfers would only use 5% of the target, so fees would fall while the network is crowded.
- **Skipped slots count as empty blocks.** Otherwise a fee that is too high would never fall again: no transactions, no blocks, no change.

Fees are not burned. 30% go to the community pool and the rest to the proposer of the block.

Balances are `u128`. In JavaScript they **must** be `BigInt`, and in JSON always a string.

## 5. Consensus

All rules are in **[CONSENSUS.md](CONSENSUS.md)**. In short:

- **More than 2/3 of the votes accept every block before it is recorded**, so recorded blocks are final. The chain never forks, and no block is ever undone.
- One slot is one round: propose, *prevote*, *precommit*. The rules follow Tendermint.
- Votes follow the stake. If the owners of 1/3 of the votes or more are offline, the chain stops until they are back. That is a decision: stop, instead of fork.
- Without transactions there are no proposals and no votes.
- Rules can change in a certain slot without starting the network again.

**Validators.** Elected every hour by stake, 16 at most. Whoever cheats loses 5% and is banned, and whoever is offline leaves the list until it is back. The rules are in [STAKING.md](STAKING.md).

**Validators in browsers** (step 7d, [rules](STAKING.md#validators-in-browsers)). The vote is on the disk before it is sent, which IndexedDB can promise with `durability: 'strict'`. If several devices have the same wallet, the chain decides which one votes. A tab that is closed only misses the rewards. On phones the screen has to stay on, because the system stops tabs in the background. Their stake is small compared with that of the servers. If it ever comes near 1/3 of all votes, this has to be looked at again, because phones that go offline together could stop the chain.

**Spreading blocks.** Blocks and proposals are sent as a header and a list of transaction hashes (a *compact block*), and the receiver asks for the transactions that it does not have. Sending whole blocks takes 1-2.5 seconds per hop on a bad mobile network.

States of a transaction: **waiting -> final**.

### Protocol between nodes

Code: `net/`. This crate only decides what to send, without opening connections or reading a clock. So WebSockets, WebRTC and simulations use the same code.

- **The first message** has the hash of the genesis, a fingerprint of the rules, and the newest header **with its certificate**. Without this proof, anybody could claim to have a longer chain, and validators would stop proposing to wait for it.
- **Catching up:** at most 16 blocks per request from one node, after their headers and one certificate for all of them. The first message also names the oldest block that is still stored, because browsers and phones forget old blocks. New nodes only ask nodes that still have everything. A node that is silent for more than 10 seconds is disconnected, and another one is tried. A whole request also has 5 seconds for each block, and the peers that can help take turns: first those that have proven to have more blocks, then those that only say so. If the transactions of a new block or proposal do not arrive within 2 seconds, somebody else who has announced it is asked too.
- **Transactions:** are offered by their id, and only asked for from one node at a time. One request is answered with 3 MB at most, and the rest is asked for again later.
- **Two connections between the same nodes:** the id in the first message proves nothing, since every node tells it to everybody. So a node only closes a second connection that it has opened itself. Otherwise somebody could keep another node away by using its id first. A call from a node that seems to be connected already is accepted, and the older connection has to answer within 5 seconds. Two nodes that call each other keep both connections: each sends its news over the one that it has opened, and answers requests on both. They count as one peer.
- **Breaking the rules** (forged signatures, damaged messages, blocks from the future) ends all connections of this IP address and blocks it for 10 minutes (for IPv6, its whole /64), unless it is an address that many may share. A transaction whose signature can only be judged by looking at other waiting ones is not counted against whoever sent it.
- **Incoming connections:** 500 at most, and 20 from one address or /64. A whole /48 of IPv6, which some providers give to one customer, has 80. Addresses of the own machine and network (loopback, private, link-local, 100.64.0.0/10) are not limited without `--behind-proxy`, since a proxy may stand for many. With it, the last entry of the header counts, and a request without the header is neither limited nor blocked.
- **Time and memory for others:** one thread decides and votes. One address can use a quarter of its time in the long run, where 20 MB of answers count as a second. What the node was waiting for, such as blocks and votes, costs nothing. Whoever has used up its share is heard later. At most 8 MB wait to be sent to one address, and 128 MB to all.
- **Proposals and votes** are only sent to servers. Those of others are offered by their hash first. Browsers get blocks that are already final, with their certificate.
- **Votes that come too early** (for the block after the next one) are kept for a moment.

### Nodes in browsers

Code: `chain/src/recent.rs`, `wasm/`, `web/src/lib/`, `web/worker/`.

- The node runs in a Web Worker. The page only holds the connections, because workers have no WebRTC.
- **Signaling** is in the Worker that also serves the website (`/api/signal`), with one Durable Object per network. It only introduces browsers to each other. Nothing is stored, and blocks and transactions never pass through it.
- Every browser looks for 4 others and accepts 8 at most.
- **The map** uses the city that Cloudflare finds for an IP address, rounded to about 10 km, and only for nodes that agree.
- Only one tab runs the node. Another tab can take over.
- Transactions that are not in a block yet are stored, and sent again when Kisinode is opened the next time.
- The password is asked for every transaction, so keys never stay in memory. The only exception is a validator, which signs all the time while it runs.
- The website has a Content Security Policy: only its own scripts may run.

Known limits:

- If the clock of a device is more than one slot behind, valid blocks look as if they came from the future, and the node cannot catch up.
- Two browsers behind strict NATs need TURN, which is not set up yet. They can still talk through a server.

### Coming back after a long time

The website, or the program itself, names a recent block that has to be a part of the chain. A browser that lacks more than 1,000 blocks takes the state after that block from others, and checks everything from there on. All rules are in [CONSENSUS.md](CONSENSUS.md#new-nodes).

## 6. Transactions and wallet

Code: `core/src/transaction.rs`, `core/src/address.rs`, `core/src/amount.rs`, `core/src/wallet/`.

### Transactions

| Part | Content | Kept |
|---|---|---|
| Body (117 bytes for a transfer) | `chain_id`, `nonce`, sender, `gas_limit`, `max_fee_per_gas`, `max_tip_per_gas`, action | Forever |
| Witness (2,422 bytes) | Signature, and the public key only in the first transaction of an account | Can be pruned once final |

- Actions: `Call` (transfer, or call a contract), `Create` (deploy a contract), `RotateKey` (change the key), `Stake`. Since block 286 also `Batch` and `Sponsored` ([KIP-2](../kips/kip-2.md)), and `Session` ([KIP-3](../kips/kip-3.md)).
- The id of a transaction is a hash of its body alone, and this id is what is signed. Nodes that have pruned the signature can still calculate it.
- Every transaction has only one valid form in bytes. The public key **must be there** if the ledger does not know it yet, and **must not be there** otherwise, so that nobody else can change the size of a transaction.
- `chain_id` and `nonce` keep transactions from being used on another network, or twice.
- `sig_type` is the first byte of public keys and signatures (1 = ML-DSA-44, 2 = reserved for ML-DSA-65). Unknown algorithms are refused while reading.
- Every kind of signature has its own FIPS 204 `context` (`KISI-v1/tx`, `/block`, `/prevote`, `/precommit`, `/contract`), so nobody can use a prevote as a precommit.
- Nodes take up and pass on no transaction of more than 64 KiB, which is enough for the largest contract that the EVM allows. This is a rule of the nodes: a block only has its own limit of bytes and gas.

### Addresses and amounts

- An address has 20 bytes from the hash of the **first** public key, so the key can change while the address stays.
- It is written as `kisi` and 33 characters in Base58, 37 altogether, for example `kisi29sZukF5vMLeB6j2mtQhrs9b5jPaxAtsY`. They hold the 20 bytes and 4 bytes of a checksum: the start of the hash with the tag `KISI-v1/address-text`. A mistyped address passes once in 4.3 billion times. The prefix keeps people from using addresses of another blockchain. Upper and lower case matter, and 0, O, I and l never appear.
- 34 characters, as on Tron, would leave only 15 bits for the checksum, so one of 30,000 mistyped addresses would pass.
- Until December 25, 2026, addresses were written in Bech32m, with 43 characters (`kisi1...`). They are still read everywhere. Contracts and Ethereum tools use `0x...`. If that mixes upper and lower case, it must follow EIP-55.
- The protocol only uses the 20 bytes, so nodes with the old and the new way to write them understand each other.
- Amounts are read and written as plain decimals (`1.5`). `core/` refuses commas, signs and separators. The website translates them first.

### Smart contracts

Code: `core/src/evm/`. How to use them, and every difference from Ethereum, is in [CONTRACTS.md](CONTRACTS.md).

- `revm` with the rules `OSAKA`, named explicitly. Only two steps are replaced: the gas at the start (with our price per byte), and the reward of the proposer (paid at the end of the block, like for other transactions).
- Contracts came with an upgrade, so the hash of the genesis did not change. Plain transfers do not go through the EVM, and were shown to have the same result.
- The state of contracts is in the same tree: `Code(address)` and `Storage(address, slot)`. Empty slots are deleted, not stored as zero.
- Status, gas and events of every transaction are hashed into `results_root`. Nodes store why something has failed, but that is not a part of the consensus.
- A transaction for a contract only gets into a block if its gas **limit** still fits, because nobody knows what it will use before it has run.

### Wallet

- A phrase of 24 English words (BIP-39). All keys come from it, so these words are the whole backup, including changed keys.
- **Passkeys (web).** A wallet can be made without a password. Its 24 words come from a secret of 32 bytes inside the passkey: `SHA3-256(tag, output of the PRF)`. See [below](#passkeys).
- Keys are derived as `SHA3-256(tag, BIP-39 seed, sig_type, account number, rotation number)`. Nothing can be derived from public keys as in BIP-32, because ML-DSA does not support that safely. So the same words do **not** open an account in the wallet of another blockchain, and the other way round.
- Vault (web and exported files): Argon2id with 64 MiB and 3 passes, then XChaCha20-Poly1305. Passwords have at least 8 characters. The cost of Argon2 is stored in the vault, so it can be raised later without breaking old ones.
- Android: the key is wrapped with the Keystore (step 10).

`core/` never reads a clock or random numbers. Callers pass such values in, so that the result is the same on every target.

### Passkeys

A passkey gives a secret of 32 bytes with the PRF extension of WebAuthn, and only after its owner has confirmed with a finger, a face or a PIN. The secret is the same on every device that gets a copy of the passkey.

| Way | Where the 24 words come from | On a new device |
|---|---|---|
| Create a wallet with a passkey | From the passkey | Choose "Sign in with a passkey", or type the 24 words |
| Change from a password to a passkey | They existed before | Still the 24 words. The passkey only opens the wallet in this browser |

- **The cloud belongs to whoever keeps the passkey** (iCloud Keychain, Google Password Manager, or another password manager). Kisinode stores nothing on a server.
- **The 24 words are still the main backup.** A deleted passkey cannot be made again. So the home page reminds people until they have seen the words.
- **Safe from quantum computers.** The PRF is HMAC-SHA-256. The signature of a passkey (ES256) is not, but nothing here uses it. How Apple or Google encrypt their sync is out of our control.
- The input of the PRF (`KISI-v1/passkey`) and the way from there to the words **must never change**. The values are pinned in `core/tests/wallet.rs`, and were compared with a separate implementation in Python.
- The first byte of the user id tells the two ways in the table apart, so that a passkey which only opens a wallet does not make a confusing empty one.
- Whether a PRF is supported depends on the browser **and** on what keeps the passkey. Without it, the app suggests the 24 words.

## 7. Tokenomics

- Supply: 1,000,000,000 KISI, all of it after 40 years
- `reward(n) = 101,500,000 x 0.9^(n-1)`, n = 1..40
- 70% for stakers, 30% for the **community pool** (faucet and education). Fees are shared the same way
- A year has 365 real days, counted in slots since the first election

| Year | Rewards (millions) | Paid in total |
|---|---|---|
| 1 | 101.50 | 10.2% |
| 5 | 66.59 | 41.6% |
| 10 | 39.32 | 66.1% |
| 20 | 13.71 | 89.2% |
| 40 | 0.67 | 100% |

**How it is calculated.** The formula itself overflows `u128` on the way. Therefore:

- The last year pays everything that is left. The genesis already has 1 million KISI, so this year is smaller than the formula says (0.67 million, not 1.67).
- A function for the total emission `E(slot)` follows this schedule. The reward for a span of time is `E(end) - E(start)`.
- It counts slots, so empty ones do not make the schedule longer, and the total is always exactly 1 billion.
- What validators miss while they are offline goes to the community pool.

**Rewards for nodes without stake** are an experiment for later. Nobody knows a way that keeps fake nodes out without a deposit or an identity, so do not promise them.

## 8. Storage and data

Assumes 100,000 transactions per day (about 7 per slot, so every slot has a block) and 32 validators.

| Data | Estimate |
|---|---|
| Transactions | 7.6 GB per 30 days |
| Votes, if each arrives once | 68 GB per 30 days |
| Headers | 0.1 GB per 30 days |
| Votes with 4 validators | 8.5 GB per 30 days |
| Stored by servers: certificates of every 16th block | 1.4 GB per 30 days, can be pruned |
| Archive after pruning | about 9 GB per year, without the state |

- **Votes on every block cost a lot.** That is fine for servers. A validator on a phone uses about 230 MB per month with 16 validators while the network is quiet, but 45 GB if every slot has a block. The website says so before somebody starts one.
- Every account stores a public key of 1,312 bytes, so 100,000 accounts take about 140 MB. Accounts may need a small deposit one day, which comes back when they are deleted.
- Processing a full block of transfers, including writing to SQLite with 100,000 accounts: about 9 ms on a server. Full blocks of contracts: about 0.1 seconds for most, and 0.4 seconds at most.
- Results and events of every transaction are stored. Browsers keep them for the blocks that they still have, and for the transactions of the user.
- Waiting transactions are only in memory. If a node stops, the sender has to send them again.
- A node holds 5 MB of waiting transactions. When that is full, one that pays at least 10% more per gas than the cheapest one takes its place. A transaction counts as paying what the cheapest one before it pays, and the last one of a sender leaves first, so there is never a gap. 500 KB of the 5 MB are kept for check-ins and proofs of cheating.
- Votes of others are offered first and sent when asked for, so that they are not sent again and again.

## 9. Risks

| Risk | What we do |
|---|---|
| Many fake people at the community pool | The faucet limits claims per address and per IP address, with Turnstile |
| Many phones offline at once | Most stake is on servers, and validators that are offline leave the list within two hours |
| Blocks that are slow on purpose | Gas prices follow the real time in Rust and WASM, measured again whenever `revm` is updated |
| The chain splits | One verifier on every target, results pinned in tests, `fips204` to compare with, and voting rules tried in every order of events |
| 1/3 of the votes offline | The chain waits and does not fork. Validators are spread over several providers |
| A bug in the cryptography | Exact versions, `cargo audit` in CI, `sig_type` |
| `webrtc` changes, or fails on phones | Passed in Chromium ([step 0b](PHASE-0B.md)), hidden behind the trait `Transport`, tested on phones with the app |
| Traffic | Validators use Wi-Fi, all others are light nodes |
| Everything on our own servers | Anybody can become a validator, and stake moves to others |
| The Play Store refuses the app | The app can be downloaded directly (section 14) |
| Law | No promise of profit. Check the rules of the authorities before any trading |

## 10. Steps

| Step | Content | Done when |
|---|---|---|
| 0 | Benchmark of ML-DSA on phones and in browsers | Times for signing and verifying are known for a cheap phone and a better one |
| 0b | Largest risks: `webrtc` between native programs and Chromium, `revm` and `jmt` in wasm32 | **Done**, see the [results](PHASE-0B.md) |
| 1 | Wallet and transactions | **Done**: vectors of ACVP and Wycheproof pass natively and in WASM |
| 2 | Ledger of 1 node | **Done**: the same state root natively, in WASM and in SQLite |
| 3a | P2P between servers | **Done**: a new node catches up the whole chain, and transactions and blocks spread through other nodes |
| 3b | Nodes in browsers | **Done**: a browser with nothing but WebRTC catches up from another browser, and the web wallet sends coins |
| 4a | Rules that can be updated | **Done**: a simulation passes an upgrade, and old nodes stop cleanly and catch up after an update |
| 4b | Several validators and finality | **Done**: deterministic simulations pass (crashes, split networks, cheaters), and 4 real validators go on while one is off ([results](BENCHMARK.md#the-real-network)) |
| 5 | `revm`, Solidity and RPC | **Done**: an ERC-20 token was created on the website, sent to somebody, and read with `viem` and `ethers` ([guide](CONTRACTS.md)) |
| 6 | Staking, rewards, penalties, faucet | The emission of 40 simulated years is exactly 1 billion: **passed**. **Done**: on the test network since slot 4800, with rewards every hour and a faucet ([rules](STAKING.md)) |
| 7a | English, short addresses, details of contract calls | **Done**: old links, addresses and wallets still work |
| 7b | Landing page | **Done**: runs on phones, in both languages and themes, and without animations |
| 7c | KisiScan, a public explorer with verified contracts and an API | **Done**: [kisiscan.kevincode.space](https://kisiscan.kevincode.space) shows the whole history, every balance equals the one of a node, and Hardhat and Foundry verify contracts there |
| 7d | Validators in browsers | Start and stop work in a real browser, and no crash leads to two votes: **passed** in Chromium, on the public network, and in simulations. Real phones are missing |
| 7e | Snapshots and checkpoints | **Done**: new nodes start without checking every block, and old validators cannot fool them ([rules](CONSENSUS.md#new-nodes)) |
| 8a | License, KIPs, clearer stake page | **Done**: AGPL-3.0, [KIP-1](../kips/kip-1.md), and a stake page with the APR |
| 8b | How much gas fits into a block | Measured on servers, in browsers and on fast phones, which manage more than three times the limit. A cheap phone is missing ([results](BENCHMARK.md)) |
| 8c | Design of the website for computers | **Done**: the owner has agreed to it |
| 8d | Sessions, batches, sponsors, randomness, system contracts, gas | **Done**: a simulation passes the upgrade, and a test notices every rule that is broken on purpose ([KIP-2 to KIP-6](../kips/README.md)) |
| 8e | Complete RPC, and a way for other websites to use the wallet | **Done**: `viem`, `ethers`, Foundry and Hardhat work, and a [sample app](../sdk/example/index.html) runs without ever seeing a key ([guide](DAPPS.md)) |
| 8f | Website for computers at `/desktop` | **Done**: it uses the same node and wallet as the mobile one, and shows the uptime of validators ([KIP-9](../kips/kip-9.md)) |
| 8g | The upgrade on the public network, Chainlist, TURN, 30 days (since December 31, 2026, block 648) | The network has run for 30 days with the new rules, and its traffic is known |
| 8k | Contracts that every network has: automatic calls, random numbers on request, scheduled calls, MultiSend, CreateX, names ([KIP-10 to KIP-14](../kips/README.md)) | **Done**: active since block 498, and tried on the public network: a name, 17 payments at once, a random number, and a scheduled call in a block without any transaction |
| 8m | Validators on servers: installer, dashboard, own domain through Cloudflare, tutorial ([STAKING.md](STAKING.md#validators-on-servers)) | The installer passes on real servers with systemd, and a validator is run through the dashboard alone |
| 8n | Documentation on the website, with guides in English and Indonesian | **Done**: every link is checked by the build |
| 9 | Audit and evaluation | **Done by ourselves**: every high and medium finding is fixed and runs on all servers ([report](AUDIT.md)). An independent audit is still missing |
| 10 | Android app, light nodes | 2 browsers and 1 phone are in sync |

## 11. Decisions

Decided for step 6 (December 25, 2026):

- Smallest stake of a validator: 1,000 KISI. Withdrawing takes 7 days
- Deposits for accounts and rewards for nodes without stake are postponed, because nobody knows a way that keeps fake nodes out

Decided for step 7 (December 25, 2026):

- English everywhere, with Indonesian as a choice on the website and the faucet
- Addresses with 37 characters
- Validators in browsers, on computers and on phones
- The explorer is called KisiScan, at `kisiscan.kevincode.space`, with its code in the private repository `ikhsan0x/kisinode-explorer`
- No backup of KisiScan's database. The chain brings everything back except the verified source code, which its author can send again
- No empty blocks ([why](CONSENSUS.md#why-blocks-are-only-made-when-there-are-transactions))
- Checkpoints are good for 5 days, and come from the website or the program. Snapshots every 6 hours. Servers keep checking all blocks by default
- Light nodes come with the Android app

Decided for step 8 (December 25, 2026):

- AGPL-3.0 for the node and the website, so that changed versions stay open. MIT for `sdk/` and `contracts/`, so that anybody can build on them. Versions before this one named MIT or Apache-2.0
- Every change of the rules needs a [KIP](../kips/README.md)
- The gas limit may only rise as far as a phone of the middle class still follows the chain in its browser
- Other websites reach the wallet through a window of its own ([KIP-7](../kips/kip-7.md)), with the library in `sdk/`
- Two websites at one address: `/app` for phones, `/desktop` for computers. They share the wallet and the node

Decided for games (January 2, 2027):

- Games have their own website, `games.kevincode.space`, with the code in the repository `ikhsan0x/kisinode-games`. A mistake there cannot touch the wallet, and they use the library like every other website
- The first one is [Kisi Box](BOX.md): fixed chances that nobody can change, and about 96% go back to the players

To be decided before the wallet is released to the public: the final domain (section 15).

## 12. Rules for the work

- Code comments, texts and docs are in English. The website also has Indonesian
- Git pull and commit happen only in Claude Cloud
- Research and searches in the code use code-review-graph

## 13. Versions

Checked in the official registries on December 23, 2026 (UTC). Check again when setting up a part, then pin.

| Tool | Version |
|---|---|
| Rust | 1.100.1 |
| `ml-dsa` / `fips204` | 0.1.3 / 0.5.2 |
| `sha3` / `borsh` / `jmt` | 0.12.0 / 1.9.0 / 0.12.0 |
| `argon2` / `chacha20poly1305` | 0.6.0 / 0.11.0 |
| `bip39` / `bech32` | 3.0.0 / 0.12.0 |
| `revm` | 43.0.3 |
| `webrtc` / `tokio-tungstenite` | 0.21.5 / 0.30.0 |
| `rusqlite` / `axum` | 0.44.0 / 0.8.9 |
| `solc` / OpenZeppelin | 0.9.0 for `contracts/src/kit`, 0.8.39 for the others / 5.6.1 |
| `viem` / `ethers` | 2.58.15 / 6.18.0 |
| `wasm-bindgen` / `uniffi` | 0.2.130 / 0.33.0 |
| SvelteKit / Svelte / adapter-static | 3.7.0 / 5.63.0 / 4.0.2 |
| Android Gradle Plugin | 9.5.3 |
| Gradle | 9.9.4 |
| Kotlin | 2.5.0 |
| Compose BOM / JNA | 2026.12.00 / 5.19.1 |
| NDK | r28 or later |

`fips204` has to be 0.5.2 or later, because that version fixes RUSTSEC-2026-0682 and RUSTSEC-2026-0707.

## 14. Building and distributing the app

Output: `arm64-v8a`, `armeabi-v7a`, and universal (both ABIs of ARM). Debug builds add `x86_64` for emulators. `armeabi-v7a` is only a light node.

```kotlin
android {
    buildTypes {
        release {
            // Shrink and obfuscate Java/Kotlin code with R8
            isMinifyEnabled = true
            // Remove unused resources
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }
    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "armeabi-v7a")
            // Also build one APK containing both ABIs
            isUniversalApk = true
        }
    }
}
```

`proguard-rules.pro` (UniFFI uses JNA):

```
# Keep JNA and generated bindings, which are accessed by reflection
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-dontwarn java.awt.**
```

R8 does not shrink native libraries in Rust. `Cargo.toml` sets their size, and `opt-level` follows [BENCHMARK.md](BENCHMARK.md). Never use `panic = "abort"`: UniFFI catches panics of Rust by unwinding, and without that the app would die at once.

### Rules of Android that matter for the design

- **Foreground service.** The type `dataSync` is limited to 6 hours in 24 for apps that target Android 15 or later. Validators use `specialUse`, for which the documentation names no limit, but Google reviews the reason if the app goes to Play.
- **Memory pages of 16 KB.** Required for 64-bit libraries. NDK r28 and later do it by default.
- **Developer verification.** Applies in Indonesia since September 30, 2026, for stores that take part. The FAQ of Google says that direct downloads are not affected yet and follow worldwide in 2027, while the page about limited accounts sounds stricter. Check again before the release.
- **Account with *limited distribution*.** Free, without an identity card, 50 devices at most. Enough for a first test network. The full account costs $25.
- **Play Store.** Forbids mining on the device, and does not mention staking or validating, so nobody can be sure to pass the review.

## 15. Deployment

| Part | Place | Free limits |
|---|---|---|
| Website | Workers static assets, `kisinode.kevincode.space` | Requests without a limit |
| Signaling | Worker + Durable Objects | 100,000 requests per day. 20 incoming WebSocket messages count as 1 |
| Relay | TURN of Cloudflare | 1,000 GB per month, then $0.05 per GB |
| Validator 1 | Railway, Singapore, `node.kevincode.space` | None, paid by usage (about $0.1 per month) |
| Validator 2 | Northflank, Western Europe, `node2.kevincode.space` | 1 project, 2 services, but only 1 volume |
| Validator 3 | Railway, western USA, `node3.kevincode.space` | Like validator 1 |
| Validator 4 | Railway, Amsterdam, `node4.kevincode.space` | Like validator 1 |
| Public RPC | Northflank, `rpc.kevincode.space` | The second service, without a volume |
| Faucet | Worker `kisinode-faucet` + Durable Object + Turnstile, `faucet.kevincode.space`. Its code is in the private repository `ikhsan0x/kisinode-faucet` | Like signaling |
| KisiScan | Railway at first, later a server of our own: full node, indexer, website with API, PostgreSQL, Redis | None, paid by usage (about $3-4 per month) |

- Signaling **must** use WebSocket hibernation. Otherwise connections that do nothing still use up the quota for duration.
- The Worker only introduces peers. Blocks go through WebRTC.
- `web/static/network.json` decides which network the website uses: genesis, addresses of servers (`wss://`), and ICE servers. Another genesis means a new network, and all balances are lost.
- The current test network runs since December 24, 2026, with four validators. It is the second one: the first (one validator, 4 blocks) was stopped on the same day, and all balances and nonces were moved.
- **What stops the chain:** two validators offline at the same time. Northflank, or one region of Railway, does not stop it, but all of Railway does. So one of them should move to a server elsewhere.
- Validators are built from `deploy/Dockerfile` and pinned to one commit, so pushing to the repository does not restart them. **Update one at a time**, and wait until it has caught up before the next one.
- Every validator makes its own key in its volume (`/data/v2`). It never leaves that server. `start-validator key` prints the public key for the genesis.
- `PEERS` names the validators to connect to. One of each pair is enough: 1 → 2, 2 → 3 and 4, 3 → 1 and 4, 4 → 1.
- Never run a validator without a volume. After a restart it would forget its votes and could choose two different blocks. Ordinary nodes (`join-network`) are fine without one, because they can download the chain again.
- Contracts exist since slot 2498 (December 25, 2026, 01:30 UTC), with the first upgrade of this network.
- Staking exists since slot 4800 (December 25, 2026, 05:20 UTC), with the second one.
- The third one started at slot 35400 (December 27, 2026, 08:20 UTC, first block 286): batches, sessions, random numbers and new prices, see [KIP-2](../kips/kip-2.md) to [KIP-6](../kips/kip-6.md).
- The fifth one started at slot 122550 (January 2, 2027, 09:35 UTC, first block 860): the stricter rules of [KIP-20](../kips/kip-20.md).
- The fourth one started at slot 67200 (December 29, 2026, 13:20 UTC, first block 498): the contracts of [KIP-10](../kips/kip-10.md) to [KIP-14](../kips/kip-14.md).
- **Only the Durable Object has the key of the faucet.** Its address is part of the rules of the network, so deleting the object would mean changing the address with an upgrade.
- **Decide on the final domain before the wallet is released to the public.** Browsers tie data to the address of a website, so moving means that every user has to restore the wallet from its words. Passkeys are tied even more: the old ones cannot be used at all on a new domain, so only the 24 words help.

### Moving a validator to another server

**With stake, step 2 matters even more:** two machines with the same wallet can lose 5% of the stake, and their place forever. The program tries to prevent that (see [STAKING.md](STAKING.md#penalties)), but do not rely on it.

Everything that makes up a validator is in its volume, in `/data/v2`: the wallet (`validator.kisi`), its password (`password`), the genesis, all blocks, and the record of its votes.

1. On the new server: `docker build -f deploy/Dockerfile -t kisinode .`
2. Turn off the service at Railway. **Two validators with the same wallet must never run at the same time**, because they could vote for different blocks. The other three validators keep the chain going meanwhile.
3. Copy all of `/data` to the server, for example to `/srv/kisinode`. Copy `chain.sqlite` together with its files `-wal` and `-shm`, if there are any.
4. Run: `docker run -d --restart always -v /srv/kisinode:/data -p 127.0.0.1:5475:5475 -e PEERS="wss://node2.kevincode.space wss://node3.kevincode.space" kisinode`
5. Put a TLS proxy in front that writes the address of the visitor to `X-Real-IP`. It must replace whatever the visitor sends, because blocking uses this address.
6. Point the old address, such as `node.kevincode.space`, to the server. Nothing changes for the website and the wallets.

Steps 2 to 4 were tested in a local container with the version for one validator: the chain was intact after a forced stop, and the validator went on from the copy of its data.

## 16. How much history nodes keep

All nodes use the same chain. Only the amount of history differs.

| Node | Keeps |
|---|---|
| Browser | The newest state, the last 1,000 blocks with their signatures, its own transactions |
| Server with `--snapshot` | Everything since its checkpoint |
| Explorer, archive (PC or server) | Everything since the first block |


Nodes in browsers must be able to catch up again if IndexedDB was deleted. That is normal: Safari deletes the data of websites that were not touched during 7 days of use, unless they were added to the home screen. So the web wallet has to insist on writing down the words from the start.

## 17. Explorers and full nodes

- **The explorer in the wallet** reads the data on the device: TPS, median gas price, how full blocks are, transactions per minute, newest blocks and transactions, pages for addresses and validators. In a browser it only covers the newest blocks.
- **What the numbers mean.** TPS counts the slots that ended in the last 60 seconds. The median gas price (base fee and tip) comes from about 100 recent transactions, in Gwei: 1 Gwei = 0.000000001 KISI.
- **The page of the validators** shows blocks, transactions, fees earned, and the last block that a validator has built or signed. Whoever did not appear in the last 20 blocks is marked "Not seen". There is no number of missed slots, because slots without transactions are empty anyway.
- **KisiScan** (step 7c) is a website of its own with the whole history, verified source code of contracts, and a public API. Its data comes from a full node of its own.
- **Full node:** a separate program in Rust (`node/`, command `kisinode`) that uses `core/`. It keeps all blocks, and the state of the last 1,000.
- **Local API:** HTTP and JSON at `127.0.0.1:5474`. Amounts are always strings. JSON-RPC like on Ethereum is at `/rpc`, without a rate limit.
- **Calls that run contracts** (`eth_call`, `eth_estimateGas`, traces, `eth_simulateV1`) read the chain as it was when they arrived, through a database connection of their own. So a slow one does not hold up blocks and votes. Only one runs at a time, which leaves the other processors to the blocks. See [BENCHMARK.md](BENCHMARK.md#validators-on-servers).
- `kisinode join` joins the public test network without any preparation, because the genesis and the addresses of the nodes are part of the program (from `web/static/network.json`).

### Benchmark of the network

`kisinode bench` measures a running network: from one address to many new ones, and back.

- The new addresses come from the 24 words of the wallet that pays, starting with account number 1,000,000. So no coins can be lost: `--collect` finds and returns what an interrupted test has left behind.
- The limit follows from the rules: 38 transfers per block, or 6.3 TPS. The first transaction of every new address brings its public key, so only 25 of those fit. The benchmark makes sure that the network really gets there.
- Full blocks raise the base fee by up to 1/8 per block. In a local test, 52 full blocks in a row raised it from 1 to 358 Gwei. That is right, and it falls again when the network is quiet.
- Every new address adds about 1.4 KB to the state of all nodes, forever. For long measurements, raise `--rounds` and not `--accounts`.

## 18. Structure of the repository

```
core/       Rust: blocks, transactions, votes, crypto, wallet
consensus/  Rust: when to vote and what is final, no clock, network or storage
net/        Rust: peer-to-peer protocol, no sockets
chain/      Rust: blocks, state and waiting transactions of any node
node/       Rust: full node, local API, command line wallet
bench/      Rust: ML-DSA benchmark, native and browser
wasm/       Rust: browser bindings
web/        SvelteKit site and wallet, and the signaling Worker in web/worker
contracts/  Solidity: the token of the website, and a contract for tests
docs/       Plan and measurements
kips/       Proposals for changes of the rules
spikes/     Step 0b risk checks, removed once the real code covers them
android/    Kotlin app                         (step 10)
```

## 19. Brand

**Slogan:** Post-quantum blockchain in your hand

**Description:** Kisinode is a lightweight, post-quantum blockchain where phones and browsers can be nodes, with EVM-compatible smart contracts. Built for education.

### Logo

Idea: a coin with one hexagon (*kisi* means lattice) that is split by the lines of its own lattice. The pieces form the letter K. File: `web/src/lib/assets/logo.svg`.

| Element | Specification (grid of 512 x 512) |
|---|---|
| Circle | Center (256,256), radius 256, violet |
| Hexagon | Center (256,256), radius 194, a corner at the top, white |
| Gaps | 34 wide, from the center to the top, bottom, upper right and lower right |
| Corners | Rounded by 5 |

- Never stretch it, turn it, or give it a shadow
- In one color (notification icon, print): only the hexagon, without the circle
- App icon: violet background, with the hexagon at 86% to stay in the safe zone
- It was compared with the logos of 16 large coins, but **not with registered trademarks**. Do that before the public release

### Colors

| Role | Dim | Dark | Light |
|---|---|---|---|
| Ground | #0B1020 | #000000 | #F3F5FB |
| Panel | #141B31 | #0C0C0F | #FFFFFF |
| Text | #E8ECF8 | #F7F7F8 | #0B1020 |
| Main action | #2EE6C5 | #2EE6C5 | #0A7A68 |
| Block | #2EE6C5 | #2EE6C5 | #0E9F86 |
| Transaction of the user | #7C6CFF | #8B7DFF | #6554F0 |
| Logo | #6C5CFF | #6C5CFF | #6C5CFF |
| What stake earns | #4ADE80 | #4ADE80 | #0B7A3B |

Typefaces: Atkinson Hyperlegible Next and Mono, because they do not confuse 0 with O or 1 with l. That matters for addresses and the 24 words. The website serves them itself, not from Google.

### App

The screens for web and Android are approved. What to remember when building them:

- **The lattice of blocks:** one hexagon for one slot of 6 seconds. People see how their transaction gets into a block, and is final.
- **Main tabs:** Home, Map, Node, Explore. Settings are in the upper right corner.
- **The map of nodes** is never more precise than a city, and only shows nodes that agree. This is **off from the start**.
- **The menu at the bottom** is on all pages once there is a wallet, and all pages have the same width (480 px), including the explorer.
- **The countdown** while sending comes from the schedule of the next slot, plus 1 second on the way, plus one slot for every full block ahead in the queue.
- **The speed of a node** is the time for a Ping and its Pong in the protocol, measured every 10 seconds.
- **Theme:** Dark (almost black), Dim (dark blue, and the default), Light, or like the device.
- **What stake earns** is green everywhere.
- **Language:** English and Indonesian. The 24 words are always English.
- **Changing the key** does not help if somebody knows the 24 words, because the new key comes from the same words. The app must suggest a new wallet.
- **Updates inside the app** are only for APKs that were downloaded directly. The version of the Play Store is updated there.

### Website for computers

`/desktop` uses the same wallet, node and settings as `/app`, and most pages have the same path below it. Pages that only computers have are in `DesktopPath` of `web/src/lib/view.ts`.

- **The menu** is at the left. Below 1100 px, only its icons are left. On phones, links to `/desktop` lead to `/app`.
- **On a large screen**, `/app` offers the other website once, and remembers the answer.
- **Ctrl K** finds pages, people, contracts, own transactions, and anything on the chain.
- **Whole history:** browsers forget old blocks, so long statistics, all tokens and all accounts come from KisiScan. Pages work without it. Everything that somebody signs comes from the node in the browser.

### What the wallet does with the contracts of the network

Both websites, from the upgrade with `"services": true` on ([KIP-10](../kips/kip-10.md) to [KIP-14](../kips/kip-14.md)). Before, the pages say that this comes with the next upgrade.

- **Names** (`/names`, on a computer a tab of the wallet). Registering is one action: the page sends `commit`, waits, and sends `register`. It stores the secret before, so a closed tab can go on for a day. The own names come from the history, from what the device has looked up and from KisiScan, and each one is checked with the own node.
- **Paying a name** works wherever an address is typed for a payment. The full address is shown next to it, and the name is looked up again right before signing. If it leads elsewhere than the last time this wallet paid it, both addresses are shown, and the user has to confirm.
- **Everything about names is asked from the own node**, never from a server.
- **Payments to many** (`/desktop/send`): up to 16 as a batch, up to 300 with MultiSend, KISI or one token. What would take more than three quarters of a block is refused before signing.
- **Payments by scheduled calls** have no transaction. The node in the browser keeps them like own transactions, and the history links to the block.
- **Scheduled calls and random numbers** are tabs of `/desktop/developer`.

### Tokens, shared wallets and proofs

Pages for the contracts of KIP-16 to 18, approved as a clickable design on January 1, 2027. The logic is in `web/src/lib/kit`, the pages are in `web/src/lib/kit/ui`, and `/app` and `/desktop` show the same ones.

- Phones reach them over **More** on the first page, computers over the menu. Smart contracts are one tap further away than before, because more people need the others.
- What decides about money comes from the own node. Lists of old things come from the public RPC and are only hints: a shared wallet counts if the factory has made it, and the calls of a proposal count if the contract has their hash. Without them, nobody can agree.
- Rules of a shared wallet that could cost all money, 1 of 3 and 3 of 3, need a tick below a red warning. 2 of 3 is chosen at first.
- The last one needed agrees and pays with one transaction. If the wallet does not understand a proposal, that is not offered, and agreeing needs a tick.
- Pictures of unique tokens are never loaded by themselves, because their website would see who looks. The wallet draws hexagons from the address and the number.
- The secret of a proof is only in its link, after `#`, which no server sees.
- A network without these contracts has no `kit` in its `network.json`, and the pages say so.

### Opening animation (3 seconds)

| Time (seconds) | What happens |
|---|---|
| 0.0 - 0.8 | The circle and the whole hexagon appear |
| 0.8 - 1.8 | The lines of the lattice split the hexagon until the K can be read |
| 1.8 - 2.4 | The word "Kisinode" |
| 2.3 - 2.9 | The slogan |

- On the website: at the top of the landing page. In the app: Jetpack Compose Canvas, after the splash screen of the system, and only on a cold start
- Respect the setting for less motion

## 20. Sources

Read on December 23, 2026.

- Cryptography: [README of `ml-dsa`](https://github.com/RustCrypto/signatures/blob/master/ml-dsa/README.md), [advisories for `ml-dsa`](https://rustsec.org/packages/ml-dsa.html), [advisories for `fips204`](https://rustsec.org/packages/fips204.html), [EIP-8051](https://eips.ethereum.org/EIPS/eip-8051)
- Android: [types of foreground services](https://developer.android.com/develop/background-work/services/fgs/service-types), [time limits](https://developer.android.com/develop/background-work/services/fgs/timeout), [pages of 16 KB](https://developer.android.com/guide/practices/page-sizes), [developer verification](https://developer.android.com/developer-verification), [ML-DSA in Android 17](https://blog.google/security/security-for-the-quantum-era-implementing-post-quantum-cryptography-in-android/), [Play policy for crypto](https://support.google.com/googleplay/android-developer/answer/13607354)
- Cloudflare: [static assets](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/), [Durable Objects](https://developers.cloudflare.com/durable-objects/platform/pricing/), [TURN](https://developers.cloudflare.com/realtime/turn/faq/)
- Networks and light clients: [the crate `webrtc`](https://github.com/webrtc-rs/webrtc), [Tendermint Light Client](https://arxiv.org/abs/2010.07031)
- Web: [storage in browsers](https://web.dev/articles/storage-for-the-web), [panics in UniFFI](https://github.com/mozilla/uniffi-rs/blob/main/docs/manual/src/internals/rust_calls.md)
- Map: coastlines from [Natural Earth](https://www.naturalearthdata.com) (public domain)
