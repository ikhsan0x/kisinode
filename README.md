<img src="web/src/lib/assets/logo.svg" alt="" width="96" height="96">

# Kisinode

**Post-quantum blockchain in your hand**

Kisinode (KISI) adalah blockchain post-quantum untuk edukasi, dengan node yang berjalan di browser dan ponsel Android. Bukan produk investasi.

**Status:** Tahap 6 sedang dibuka di jaringan uji. Setiap blok disetujui lebih dari dua pertiga validator sebelum dicatat, jadi kiriman langsung final. Browser bisa menjadi node, terhubung langsung ke browser lain, dan mengirim koin lewat wallet web. Jaringan uji berjalan di [kisinode.kevincode.space/app](https://kisinode.kevincode.space/app) dengan empat validator. Kontrak Solidity bisa dipasang dari web, dan token ERC-20 bisa dibuat tanpa menulis kode. Siapa pun bisa menitipkan stake atau menjadi validator. Aplikasi Android belum ada.

- [Rencana proyek](docs/PLAN.md)
- [Cara validator menyepakati blok](docs/CONSENSUS.md)
- [Staking, reward, dan hukuman](docs/STAKING.md)
- [Smart contract dan RPC](docs/CONTRACTS.md)
- [Hasil benchmark](docs/BENCHMARK.md), bisa dicoba di [kisinode.kevincode.space/bench](https://kisinode.kevincode.space/bench)
- [Hasil uji risiko](docs/PHASE-0B.md)

> Library tanda tangan yang dipakai belum pernah diaudit independen. Jangan gunakan untuk menyimpan nilai nyata.

## Menjalankan

Butuh [rustup](https://rustup.rs) (versi Rust terpasang otomatis dari `rust-toolchain.toml`), [Bun](https://bun.sh) 1.5 ke atas, dan `wasm-bindgen`. Node.js tidak dibutuhkan.

```bash
cargo install --locked wasm-bindgen-cli@0.2.130
```

### Ikut jaringan uji yang sudah berjalan

Programnya bisa dipasang dengan Rust, atau diunduh dari halaman [Actions](https://github.com/ikhsan0x/kisinode/actions/workflows/ci.yml): buka proses terbaru yang berhasil, lalu pilih `kisinode-Windows-X64`, `kisinode-Linux-X64`, atau `kisinode-macOS-ARM64`.

```bash
cargo install --path node
kisinode join
```

Node ini menyimpan semua blok di folder `kisinode-data`, tetapi tidak ikut memberi suara. Kalau folder itu berisi jaringan lama, pakai folder lain: `kisinode join folder-baru`. Dengan Docker: `docker build -f deploy/Dockerfile -t kisinode .`, lalu `docker run kisinode join-network`.

### Menitipkan stake, atau menjadi validator

Menitipkan bisa dari halaman **Stake** di web, atau:

```bash
kisinode stake lihat                        # semua validator
kisinode stake titip saya.kisi 100          # dibagi rata ke yang sedang aktif
kisinode stake tarik saya.kisi kisi1...     # bisa diambil setelah 7 hari
kisinode stake ambil saya.kisi
```

Validator butuh PC atau server yang selalu menyala, dan stake 1.000 KISI:

```bash
kisinode join --wallet validator.kisi       # biarkan berjalan
kisinode stake daftar validator.kisi 1000 --komisi 5
```

**Jangan pernah menyalakan wallet validator yang sama di dua mesin.** Itu bisa menghasilkan dua suara berbeda, yang dendanya 5% stake. Selengkapnya di [STAKING.md](docs/STAKING.md).

### Smart contract

Biarkan `kisinode join` berjalan, lalu di terminal lain:

```bash
kisinode contract deploy saya.kisi Token.json "Kopi Susu" KOPI "1000000 ether"
kisinode contract read kisi1... "name() returns (string)"
```

`viem`, `ethers`, dan alat Ethereum lain bisa membaca rantai lewat `https://rpc.kevincode.space` (nomor jaringan 5474). Mengirim dari MetaMask tidak bisa, karena tanda tangannya tidak post-quantum. Selengkapnya di [CONTRACTS.md](docs/CONTRACTS.md).

Di jaringan sendiri, aktifkan dulu kontraknya dengan berkas `upgrades.json` di samping `genesis.json`: `[{"slot": 1, "contracts": true}]`.

### Mengukur jaringan

Biarkan `kisinode join` berjalan, lalu di terminal lain:

```bash
kisinode wallet restore sumber.kisi        # ketik 24 kata wallet sumber
kisinode bench --wallet sumber.kisi        # 50 alamat baru, 1 KISI, sekali bolak-balik
```

| Pilihan | Arti |
|---|---|
| `--accounts 200` | Jumlah alamat baru, paling banyak 1.000 |
| `--rounds 5` | Berapa kali bolak-balik |
| `--amount 2` | KISI untuk setiap alamat. Hampir semuanya kembali |
| `--collect` | Hanya mengembalikan koin yang tertinggal |

Jangan mengirim dari wallet yang sama selama pengukuran. Boleh dihentikan kapan saja dengan Ctrl+C, lalu jalankan `--collect`.

### Jaringan uji di komputer sendiri

```bash
cargo install --path node

# Wallet pertama menjadi validator dan memegang saldo awal
kisinode wallet create saya.kisi
kisinode init jaringan-uji --wallet saya.kisi
kisinode run jaringan-uji --wallet saya.kisi
```

Di terminal lain:

```bash
kisinode wallet create teman.kisi
kisinode wallet send saya.kisi kisi1... 1.5
kisinode wallet show teman.kisi
```

### Beberapa validator

Setiap validator punya wallet sendiri. Kunci publiknya dikumpulkan di satu genesis, lalu `genesis.json` yang sama dipakai semua:

```bash
kisinode wallet key teman.kisi                                    # mencetak kunci publik
kisinode init empat --wallet saya.kisi --validator 01ab... --validator 01cd... --validator 01ef...
kisinode run empat --wallet saya.kisi --p2p 0.0.0.0:5475
kisinode run folder-teman --wallet teman.kisi --p2p 0.0.0.0:5475 --peer ws://192.168.1.5:5475
```

Dengan empat validator, satu boleh mati. Jangan pernah menjalankan wallet validator yang sama di dua tempat.

### Memindahkan saldo ke jaringan baru

```bash
kisinode export jaringan-lama > saldo.json      # saat node-nya mati
kisinode init jaringan-baru --wallet saya.kisi --state saldo.json
```

Nonce ikut pindah, jadi transaksi lama tidak bisa diulang di jaringan baru. Riwayat transaksi tidak ikut.

### Wallet di browser

Jalankan node dengan `--p2p`, lalu buat situsnya:

```bash
kisinode run jaringan-uji --wallet saya.kisi --p2p 127.0.0.1:5475
```

```bash
cd web
bun install
bun run wasm && bun run build
bun run local ../jaringan-uji/genesis.json
```

Buka `http://localhost:8787/app`. Browser kedua (atau jendela penyamaran) akan terhubung langsung ke browser pertama lewat WebRTC. Kirim koin pertamanya dengan `kisinode wallet send`.

### Menambah node

Node pertama menerima koneksi:

```bash
kisinode run jaringan-uji --wallet saya.kisi --p2p 0.0.0.0:5475
```

Di komputer lain, salin `genesis.json` dari node pertama ke folder baru, lalu:

```bash
kisinode run node-kedua --peer ws://ALAMAT-NODE-PERTAMA:5475
```

Koneksi antar node belum dienkripsi. Isinya memang data publik, dan setiap blok serta transaksi diperiksa tanda tangannya.

Koin ini hanya ada di jaringan uji Anda dan tidak bernilai. API node ada di `http://127.0.0.1:5474`, misalnya `/status` dan `/blocks/latest`.

### Benchmark

Native:

```bash
cargo run --release -p kisi-bench
```

Di browser:

```bash
cd web
bun install
bun run wasm
bun run dev --host
```

Buka alamat yang tampil, lalu masuk ke `/bench`. Dengan `--host`, HP di Wi-Fi yang sama bisa membukanya.

## Test

```bash
cargo test --workspace
cargo test -p kisi-core --target wasm32-unknown-unknown
```

Test kripto memakai vektor resmi NIST dan Wycheproof, membandingkan hasil dengan `fips204` (implementasi ML-DSA kedua yang independen), dan berjalan sama persis di native dan WASM.
