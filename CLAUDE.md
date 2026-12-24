# Kisinode

Post-quantum blockchain for education. The plan is `docs/PLAN.md` (Indonesian). Read the section you are working on before changing its behaviour, and update it when a decision changes.

## Rules

- Write code comments in English. User-facing text and docs are Indonesian.
- Git pull and commit happen only in Claude Cloud.
- Commit under the name and email of the first commit on `main`, unsigned. Never add `Co-Authored-By`, session links or any other mention of an AI tool to commits or pull requests.
- `core/` must be deterministic: no clock, no randomness, no floats, no iteration over `HashMap`. Callers pass such values in.
- Crypto crates are pinned with `=`. Upgrade one only together with a full native and WASM test run.
- Pinned values in `core/tests/` are promises to users and nodes. If one changes, the encoding, addresses or key derivation changed. Never update it just to make a test pass.
- Amounts are `u128` with 18 decimals. In JavaScript use `BigInt`, and a string in JSON.
- Use `revm` with no features on every target, and sort its state changes before hashing them. See `docs/PHASE-0B.md`.
- Never sign with `k256` or `p256`. See `.cargo/audit.toml`.
- `core/` never writes to storage. It returns a `StateUpdate`, which must be stored in the same database transaction as its block.
- `net/` and `chain/` open no sockets and read no clock or random numbers. Test protocol changes with the simulations in `chain/tests/network.rs`, and raise `CHAOS_ROUNDS` and `FUZZ_ROUNDS` once before committing.
- The browser node writes each step to IndexedDB in one transaction and stops writing after the first failure. Never let it skip changes.
- Texts of the web app live in `web/src/lib/i18n/`, in Indonesian and English. Change both.
- `web/static/network.json` stays without a genesis until the public test network exists.
- Never hold the lock of `SharedNode` across an `await` or a sleep.
- Never set `panic = "abort"`. UniFFI needs unwinding.

## Commands

`spikes/` is not in the default members. Pass `--workspace` or `-p` to include it.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p kisi-core -p kisi-chain -p kisi-spike-state-evm --target wasm32-unknown-unknown   # needs wasm-bindgen-cli 0.2.130
cargo audit
cd web && npm run wasm && npm run check && npm run build
node web/tests/browsers.cjs target/release/kisinode   # needs the web build, a release build of the node, and playwright
```

## Finding code

Use the `code-review-graph` MCP tools or CLI (`search`, `query`, `impact`) before broad text searches. Run `code-review-graph build` once in a fresh clone, then `code-review-graph update` after changes. The graph lives in `.code-review-graph/` and is not committed.
