# Kisinode

Post-quantum blockchain for education. The plan is `docs/PLAN.md` (Indonesian). Read the section you are working on before changing its behaviour, and update it when a decision changes.

## Rules

- Write code comments in English. User-facing text and docs are Indonesian.
- Git pull and commit happen only in Claude Cloud.
- `core/` must be deterministic: no clock, no randomness, no floats, no iteration over `HashMap`. Callers pass such values in.
- Crypto crates are pinned with `=`. Upgrade one only together with a full native and WASM test run.
- Amounts are `u128` with 18 decimals. In JavaScript use `BigInt`, and a string in JSON.
- Never set `panic = "abort"`. UniFFI needs unwinding.

## Commands

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p kisi-core --target wasm32-unknown-unknown   # needs wasm-bindgen-cli 0.2.130
cargo audit
cd web && npm run wasm && npm run check && npm run build
```

## Finding code

Use the `code-review-graph` MCP tools or CLI (`search`, `query`, `impact`) before broad text searches. Run `code-review-graph build` once in a fresh clone, then `code-review-graph update` after changes. The graph lives in `.code-review-graph/` and is not committed.
