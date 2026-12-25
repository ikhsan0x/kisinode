# Step 0b: the largest risks

December 23, 2026. **Status: passed.** The code is in `spikes/`, and CI runs it again on every push.

| Question | Answer |
|---|---|
| Can a node in Rust exchange messages of the size of a block with a browser? | **Yes.** All messages arrive complete and in order, even over a bad network |
| Do `revm` and `jmt` run in WASM? | **Yes**, with exactly the same state root natively, in Node and in Chromium |
| Can Solidity contracts verify ML-DSA-44? | **Yes**, with a precompile |
| Does `1 ether` mean 1 KISI? | **Yes**, with 18 decimals |

## 1. WebRTC

`webrtc` 0.21.5 (Rust) and Chromium 159. Messages of 100 KB were sent and returned.

| Network | Complete messages | Round trip per block |
|---|---|---|
| Local | 100 of 100 | 4-12 ms |
| RTT 100 ms | 9 of 9 | 0.2-0.5 seconds |
| RTT 100 ms, 2% of packets lost | 9 of 9 | about 1.9 seconds |
| RTT 200 ms, 5% of packets lost | 9 of 9 | about 4.7 seconds |

Two native nodes were tested too (20 messages, all complete). That is the way between phones and servers.

**What step 3 had to respect:**

- **Size of messages.** The default of `webrtc` is 64 KB, less than one block, and sending more fails right away. It has to be raised to 256 KB, which is also the limit of Chromium. Only the crate `rtc` offers the setting, so both are pinned to the same version.
- **Do not send whole blocks.** On a bad network, one direction alone takes 1-2.5 seconds of a slot of 6 seconds, and a block has to pass several nodes. The others usually have its transactions already. So the header and a list of transaction hashes are enough (a *compact block*), and the rest is asked for. A full block shrinks from 100 KB to about 4 KB.
- **Send ICE candidates one by one** (*trickle*). Chromium in the test container never reports that it has collected all candidates, so do not wait for that.

**Encryption between nodes is not post-quantum yet.** Connections use DTLS 1.2 with plain ECDHE. DTLS 1.3 with X25519MLKEM768 is in the main branch of `webrtc`, but not released.

## 2. `revm` and `jmt`

The test history has 5 blocks: deploying a contract, a transfer, a deposit, 200 storage slots, a verification of ML-DSA, deleting storage, and one empty block. The root of every block is pinned in the test.

It also proves that:

- Light nodes can check a balance with nothing but the root, and that an account does **not** exist.
- Storage that was emptied leaves no trace in the root.
- Old versions can be pruned, and new blocks still fit on top.

**Rules for later steps:**

- **`revm` without any features, on every target.** Its defaults use libraries in C on native targets only, so native and WASM would run different code. The feature `std` also brings a source of random numbers, and does not build for WASM.
- **Sort changes of the state.** `revm` returns them in a hash map with a random order.
- **Name the version of the EVM rules** (now `OSAKA`), and never use the default of the crate. One transaction may use 16.7 million gas.
- **WASM.** `revm` adds about 450 KB (gzip). The first idea was to load it separately, but nodes in browsers check every block themselves, so it is always needed.

### Gas limit

Time for one block of about 29 million gas, on the same server as in [BENCHMARK.md](BENCHMARK.md). The state was in memory, without SQLite.

| Content of the block | Native | WASM |
|---|---|---|
| Hashing | 94-107 ms | 217-298 ms |
| Writing 1,300 new storage slots | 30-42 ms | 51-53 ms |

A limit of 30 million gas per block is fine: native nodes use less than 2% of a slot. **This did not include the cryptographic functions of the EVM**, which turned out to be much slower and were measured in step 5 ([results](BENCHMARK.md#full-blocks-of-contracts)). Phones are measured once there is an Android app.

**Price of the ML-DSA-44 precompile: 35,000 gas (proposal).** One verification takes about 0.12 ms, like 35,000 gas of hashing. For 12,000 gas, a block full of verifications would take 3 times as long as any other full block.

## 3. Security of the dependencies

`cargo audit` found RUSTSEC-2026-0387 in `crypto-bigint` 0.5.5: its timing leaks secret data. The crate is only used by `revm`, to verify signatures from public data. The advisory is excluded in `.cargo/audit.toml` together with its condition: **never sign with `k256` or `p256`** as long as the exclusion exists.

## 4. What was not answered

- **Real NATs.** The tests used one machine and a local relay. TURN and mobile networks came later.
- **Firefox and Safari.** Only Chromium was tested.
- **Real phones.** CI proves that `webrtc`, `revm` and `jmt` build for both ARM ABIs, but nobody has run them on a phone.

## Running it again

```bash
cargo test --workspace
cargo test -p kisi-spike-state-evm --target wasm32-unknown-unknown

cargo build --release -p kisi-spike-webrtc
cargo build --release -p kisi-spike-state-evm --lib --target wasm32-unknown-unknown
wasm-bindgen target/wasm32-unknown-unknown/release/kisi_spike_state_evm.wasm \
  --target web --out-dir target/state --out-name state
bun spikes/browser-check.cjs target/release/kisi-spike-webrtc target/state

# The same over a bad network: 2% loss and 100 ms round trips
LOSS=0.02 DELAY_MS=50 bun spikes/browser-check.cjs target/release/kisi-spike-webrtc target/state
```

The browser script needs the npm package `playwright`.
