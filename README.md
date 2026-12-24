<img src="web/src/lib/assets/logo.svg" alt="" width="96" height="96">

# Kisinode

**Post-quantum blockchain in your hand**

Kisinode (KISI) adalah blockchain post-quantum untuk edukasi, dengan node yang berjalan di browser dan ponsel Android. Bukan produk investasi.

**Status:** Tahap 1 selesai. Transaksi, alamat, dan wallet sudah ada sebagai library di `core/`. Belum ada tampilan wallet, jaringan, maupun koin.

- [Rencana proyek](docs/PLAN.md)
- [Hasil benchmark](docs/BENCHMARK.md), bisa dicoba di [kisinode.kevincode.space/bench](https://kisinode.kevincode.space/bench)
- [Hasil uji risiko](docs/PHASE-0B.md)

> Library tanda tangan yang dipakai belum pernah diaudit independen. Jangan gunakan untuk menyimpan nilai nyata.

## Menjalankan

Butuh [rustup](https://rustup.rs) (versi Rust terpasang otomatis dari `rust-toolchain.toml`), Node.js 22.17 ke atas, dan `wasm-bindgen`:

```bash
cargo install --locked wasm-bindgen-cli@0.2.130
```

Benchmark native:

```bash
cargo run --release -p kisi-bench
```

Benchmark di browser:

```bash
cd web
npm ci
npm run wasm
npm run dev -- --host
```

Buka alamat yang tampil, lalu masuk ke `/bench`. Dengan `--host`, HP di Wi-Fi yang sama bisa membukanya.

## Test

```bash
cargo test --workspace
cargo test -p kisi-core --target wasm32-unknown-unknown
```

Test kripto memakai vektor resmi NIST dan Wycheproof, membandingkan hasil dengan `fips204` (implementasi ML-DSA kedua yang independen), dan berjalan sama persis di native dan WASM.
