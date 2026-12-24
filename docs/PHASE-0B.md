# Tahap 0b: hasil uji risiko

23 Desember 2026. **Status: lolos.** Kode uji ada di `spikes/` dan dijalankan ulang oleh CI di setiap push.

| Pertanyaan | Jawaban |
|---|---|
| Bisakah node Rust bertukar pesan seukuran blok dengan browser? | **Ya.** Semua pesan utuh dan berurutan, termasuk di jaringan buruk |
| Apakah `revm` dan `jmt` berjalan di WASM? | **Ya**, dengan state root yang sama persis di native, Node, dan Chromium |
| Apakah kontrak Solidity bisa memverifikasi ML-DSA-44? | **Ya**, lewat precompile |
| Apakah `1 ether` berarti 1 KISI? | **Ya**, dengan 18 desimal |

## 1. WebRTC

`webrtc` 0.21.5 (Rust) dan Chromium 159, pesan 100 KB dikirim lalu dikembalikan.

| Jaringan | Pesan utuh | Waktu bolak-balik per blok |
|---|---|---|
| Lokal | 100 dari 100 | 4-12 ms |
| RTT 100 ms | 9 dari 9 | 0,2-0,5 detik |
| RTT 100 ms, 2% paket hilang | 9 dari 9 | ±1,9 detik |
| RTT 200 ms, 5% paket hilang | 9 dari 9 | ±4,7 detik |

Dua node native juga diuji (20 pesan, semuanya utuh). Ini jalur antara HP dan server.

**Yang harus dipegang saat Tahap 3:**

- **Batas ukuran pesan.** Bawaan `webrtc` adalah 64 KB, di bawah ukuran satu blok, dan pengiriman langsung gagal. Harus dinaikkan ke 256 KB, yang juga batas Chromium. Pengaturannya hanya bisa lewat crate `rtc`, jadi keduanya dikunci di versi yang sama.
- **Jangan mengirim blok utuh.** Di jaringan buruk, satu arah saja makan 1-2,5 detik dari slot 6 detik, dan blok perlu melewati beberapa node. Node lain biasanya sudah punya transaksinya, jadi cukup kirim header dan daftar hash transaksi (*compact block*), lalu minta yang belum ada. Untuk blok penuh, ukurannya turun dari 100 KB menjadi sekitar 4 KB.
- **Kandidat ICE dikirim bertahap** (*trickle*). Chromium di container uji tidak pernah menandai pengumpulan kandidat selesai, jadi jangan menunggu itu.

**Enkripsi antar node belum post-quantum.** Koneksi memakai DTLS 1.2 dengan ECDHE biasa. DTLS 1.3 dengan X25519MLKEM768 sudah ada di cabang utama `webrtc`, tetapi belum dirilis. Cek ulang di Tahap 3.

## 2. `revm` dan `jmt`

Riwayat uji berisi 5 blok: deploy kontrak, transfer, deposit, 200 slot storage, verifikasi ML-DSA, penghapusan storage, dan satu blok kosong. Root setiap blok dipin di test.

Yang juga terbukti:

- Light node bisa memeriksa saldo hanya dengan root, dan bisa dibuktikan bahwa sebuah akun **tidak ada**.
- Storage yang dikosongkan tidak meninggalkan jejak di root.
- Versi lama bisa dipangkas, dan blok baru tetap bisa ditambahkan.

**Aturan untuk Tahap 2 dan 7:**

- **`revm` tanpa fitur apa pun, di semua target.** Bawaannya memakai library C hanya di native, sehingga native dan WASM menjalankan kode berbeda. Fitur `std` juga menarik sumber angka acak dan gagal dibangun untuk WASM.
- **Urutkan perubahan state.** `revm` mengembalikannya dalam hash map yang urutannya acak.
- **Versi aturan EVM ditulis eksplisit** (sekarang `OSAKA`), jangan memakai nilai bawaan crate. Satu transaksi dibatasi 16,7 juta gas.
- **WASM.** `revm` menambah ±450 KB (gzip). Usul awalnya dimuat terpisah, tetapi node di browser memeriksa setiap blok sendiri, jadi selalu dibutuhkan.

### Batas gas

Waktu untuk satu blok ±29 juta gas, di server yang sama dengan [BENCHMARK.md](BENCHMARK.md). State disimpan di memori, belum termasuk SQLite.

| Isi blok | Native | WASM |
|---|---|---|
| Hashing | 94-107 ms | 217-298 ms |
| Menulis 1.300 slot storage baru | 30-42 ms | 51-53 ms |

Batas 30 juta gas per blok layak dipakai: native memakai kurang dari 2% slot. **Pengukuran ini belum mencakup fungsi kriptografi bawaan EVM**, yang ternyata jauh lebih lambat dan baru diukur di Tahap 5 ([hasil](BENCHMARK.md#blok-penuh-berisi-kontrak)). Angka di HP diukur saat aplikasi Android ada.

**Harga precompile ML-DSA-44: 35.000 gas (usul).** Satu verifikasi butuh ±0,12 ms, setara ±35.000 gas hashing. Dengan harga 12.000 gas, blok penuh verifikasi akan 3x lebih lambat daripada blok penuh lainnya.

## 3. Pemeriksaan keamanan dependensi

`cargo audit` menemukan RUSTSEC-2026-0387 di `crypto-bigint` 0.5.5: kebocoran waktu saat menghitung dengan data rahasia. Crate ini hanya masuk lewat `revm`, untuk memverifikasi tanda tangan dari data publik. Advisory dikecualikan di `.cargo/audit.toml` beserta syaratnya: **jangan pernah menandatangani dengan `k256` atau `p256`** selama pengecualian itu ada.

## 4. Yang belum terjawab

- **NAT sungguhan.** Uji memakai satu mesin dan relay lokal. TURN dan jaringan seluler baru diuji di Tahap 3.
- **Firefox dan Safari.** Baru Chromium yang diuji.
- **HP asli.** CI membuktikan `webrtc`, `revm`, dan `jmt` bisa dibangun untuk kedua ABI ARM, tetapi belum dijalankan di HP.

## Menjalankan ulang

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

Skrip browser membutuhkan paket npm `playwright`.
