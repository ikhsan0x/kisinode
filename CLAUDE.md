# Kisinode

Post-quantum blockchain for education. The plan is `docs/PLAN.md`. Read the section you are working on before changing its behaviour, and update it when a decision changes.

## Rules

- Everything is written in English: code comments, docs, and the texts of the command line. The web app and the landing page also have Indonesian.
- Git pull and commit happen only in Claude Cloud.
- Commit under the name and email of the first commit on `main`, unsigned. Never add `Co-Authored-By`, session links or any other mention of an AI tool to commits or pull requests.
- `core/` must be deterministic: no clock, no randomness, no floats, no iteration over `HashMap`. Callers pass such values in.
- Crypto crates are pinned with `=`. Upgrade one only together with a full native and WASM test run.
- Pinned values in `core/tests/` are promises to users and nodes. If one changes, the encoding, addresses or key derivation changed. Never update it just to make a test pass.
- Amounts are `u128` with 18 decimals. In JavaScript use `BigInt`, and a string in JSON.
- Use `revm` with no features on every target, and sort its state changes before hashing them. After updating it, run `core/tests/chaos.rs` with 25,000 `ROUNDS`, repeat the ignored test of `core/tests/contracts.rs` and compare every price in `core/src/evm/built_in.rs` with the time it takes. See `docs/CONTRACTS.md`.
- Never sign with `k256` or `p256`. See `.cargo/audit.toml`.
- `core/` never writes to storage. It returns a `StateUpdate`, which must be stored in the same database transaction as its block.
- `consensus/`, `net/` and `chain/` open no sockets and read no clock or random numbers. Test protocol changes with the simulations in `chain/tests/network.rs`, and raise `CHAOS_ROUNDS` and `FUZZ_ROUNDS` once before committing.
- The two `run` calls of a block (kips/kip-10.md) must never run out of gas, or their queue is stuck for good. After changing those contracts or a gas price, run `core/tests/services.rs`.
- Rules about money are in `docs/STAKING.md` and `core/src/staking/`. Every test there counts all money after each block. Break a new rule on purpose to see that a test notices.
- The encoding of upgrades without stakes must never change (`ChainSpec::fingerprint`), or nodes of different versions refuse each other during an update.
- The voting rules are in `docs/CONSENSUS.md` and `consensus/src/lib.rs`. After changing them, also run the ignored tests of `kisi-consensus`, and break the new rule on purpose to see that `exhaustive.rs` notices.
- A vote must be on the disk before it leaves the machine. `Node::decide` saves it, and the engine sends the outbox only afterwards. In browsers, `web/src/lib/node/worker.ts` also holds every message back until IndexedDB has finished.
- Validators in browsers follow the rules of `chain/src/claim.rs`, see "Validators in browsers" in `docs/STAKING.md`. After changing them, break each one on purpose to see that the simulations with `brows` in their name notice.
- New nodes follow "New nodes" in `docs/CONSENSUS.md`. After changing `chain/src/snapshot.rs`, `core/src/state/snapshot.rs` or what a storage keeps, break each rule on purpose to see that `chain/tests/network.rs` or `node/tests/store.rs` notices.
- Update `checkpoint` in `web/static/network.json` with every release of the node. Take it from `/api/checkpoint` of the live site.
- A block is stored only if it is final. There are no branches, and nothing is ever undone.
- Change rules of the public network only with an entry in `upgrades` of `web/static/network.json`, at a slot that lies far enough ahead to update every validator before.
- Whatever comes from strangers has a limit: for its size, for how many there are of one visitor or peer, and for the work that it causes. One of them must never use up what belongs to all. What the audit found is in `docs/AUDIT.md`. Security problems that are not fixed on all servers yet get neutral commit messages.
- CI skips jobs that the changes since the last good commit cannot affect. `.github/scripts/changes.py` lists what does not matter for a job. When a job or a program starts to read files of another folder, take them off that list. A new part of `web/tests/browsers.js` or `kit.js` needs its usual seconds there, which divide the parts among the machines.
- Agents that work in several worktrees need a `CARGO_TARGET_DIR` each, or cargo mixes up their crates.
- The browser node writes each step to IndexedDB in one transaction and stops writing after the first failure. Never let it skip changes.
- What it writes is a log, see `chain/src/journal.rs`. The format of its records and keys is stored in browsers. After changing it or the sweep, break each rule on purpose to see that the tests there notice, and run the `storage` part of `web/tests/browsers.js`.
- Use Bun for everything in `web/`, never Node.js or npm. `wrangler dev` does not work in Bun, so `web/scripts/serve.ts` starts Cloudflare's runtime directly.
- A passkey wallet is derived from the input `KISI-v1/passkey` in `web/src/lib/passkey.ts` and the tags in `core/src/wallet/passkey.rs`. Changing either one locks people out of their wallets.
- The browser worker reports to the page only from its timer. Reporting for every message made catching up three times slower.
- `contracts/build` is committed, because the website and tests use it. After changing `contracts/src`, run `bun run build` there.
- `contracts/src/kit` is compiled with Solidity 0.9.0, everything else with 0.8.39, because the network has installed the code of that compiler. After changing the kit, run `core/tests/kit.rs`, then `bun mutate.ts` in `contracts`, which breaks every line on purpose.
- `contracts/src/KisiBox.sol` holds money of players, see `docs/BOX.md`. After changing it, run `core/tests/revised.rs`, then `bun mutate.ts KisiBox` in `contracts`. The chances and the order of drawing are also in `src/lib/draw.ts` of the repository `kisinode-games`. A game that runs can never change, so a change needs a new contract.
- `contracts/src/first` holds the code that KIP-20 replaces. Nodes need it for older blocks, so it must never change, and the code after it goes on with the same storage: only ever add variables at the end.
- The rules of KIP-20 are tested by running the old tests again (`core/tests/revised.rs`, `chain/tests/network_revised.rs`). A test that differs asks `is_revised()`.
- A method of `node/src/rpc` that writes must not run inside `read`, which catches panics.
- Unit tests of `web/` can import modules with runes: `web/scripts/test-setup.ts` compiles them, and `web/scripts/fake-node.ts` stands in for the node. Logic about amounts, keys, names and requests of websites needs a test there.
- Texts of the web app live in `web/src/lib/i18n/`, in English and Indonesian. Change both. English is the default. Texts that only `/desktop` needs are in `web/src/lib/desktop/texts/`.
- `/app` and `/desktop` share the node, the wallet, and all logic. Links inside of the wallet go through `here()` of `web/src/lib/view.ts`, so that nobody leaves the website that they have chosen.
- Pages of the web app and addresses had other forms until December 2026. Old links go through `web/static/_redirects`, and `kisi1...` is still read everywhere. Never remove either one.
- `web/static/network.json` holds the genesis of the live test network. Changing the genesis wipes the balance of everybody.
- The four validators run one pinned commit each and keep their wallets and blocks in volumes at `/data`. Never run two validators with the same wallet, and never delete a volume. Update one at a time, because the chain stops while two are down.
- Every change of the rules of the chain, of RPC or of how websites talk to the wallet needs a KIP in `kips/`, see `kips/kip-1.md`.
- Links to the source code go through `web/src/lib/source.ts`, because the license asks for the exact version. `main` may be behind.
- `sdk/` is for websites of others, so it must stay compatible. Its result in `web/static/sdk/<version>/` is committed. After changing `sdk/`, run `bun run build` there, and raise the version before breaking anything. See `kips/kip-7.md`.
- `dashboard/dist` is committed, because the node carries it inside. After changing `dashboard/src` or the colors, icons and shapes that it takes from `web/src`, run `bun run build` there. Nothing in it may ever send KISI to another address or show a secret, see "Validators on servers" in `docs/STAKING.md`.
- After changing `node/src/dashboard/` or `node/src/cli/cloudflare/`, break each rule on purpose to see that the tests there notice, and run `dashboard/browser.js`.
- The website shows `docs/`, `kips/` and `sdk/README.md` at `/docs`. The guides for users are in `docs/guide/en` and `docs/guide/id`. Change both, and keep the names of buttons as they are in `web/src/lib/i18n/`. A link that leads nowhere fails the build.
- A release is a tag `v<version of the workspace>`. Afterwards put `VERSION` and the two hashes from its notes into `web/static/install.sh`, and the version into `web/static/release.json`, then deploy the website. Never change a file of a release.
- The window at `/connect` never starts a node and only trusts the origin that the browser reports.
- Never hold the lock of `SharedNode` across an `await` or a sleep.
- Never set `panic = "abort"`. UniFFI needs unwinding.

## Commands

`spikes/` is not in the default members. Pass `--workspace` or `-p` to include it.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# Needs wasm-bindgen-cli 0.2.130, and CHROMEDRIVER with the path of the native program
WASM_BINDGEN_USE_DEDICATED_WORKER=1 WASM_BINDGEN_TEST_TIMEOUT=300 cargo test -p kisi-core -p kisi-chain -p kisi-spike-state-evm --target wasm32-unknown-unknown
cargo audit
cd web && bun install && bun run wasm && bun run check && bun run test && bun run build
cd dashboard && bun install && bun run check && bun run test && bun run build
cd sdk && bun install && bun run build && bun run check
cd contracts && bun install && bun run check && bun test.ts ../target/release/kisinode
NODE_PATH=web/node_modules bun dashboard/browser.js target/release/kisinode   # needs playwright
sudo env KISINODE_TEST=1 sh deploy/test-install.sh target/release/kisinode   # only on a throwaway machine with systemd
bun web/tests/kit.js target/release/kisinode   # the same, for tokens, shared wallets and proofs
bun web/tests/browsers.js target/release/kisinode   # needs the web build, a release build of the node, and playwright
```

## Finding code

Use the `code-review-graph` MCP tools or CLI (`search`, `query`, `impact`) before broad text searches. Run `code-review-graph build` once in a fresh clone, then `code-review-graph update` after changes. The graph lives in `.code-review-graph/` and is not committed.
