# Kisinode Chain (KISI): Rencana Proyek

Versi 2, 24 Desember 2026. Menggantikan `plan-kisiv1.md`.

Blockchain post-quantum untuk **edukasi**, dengan node yang berjalan di browser web dan APK Android. Bukan produk investasi. Angka kapasitas adalah estimasi sampai ada hasil di [BENCHMARK.md](BENCHMARK.md).

## 0. Yang berubah dari versi 1

| Topik | Versi 1 | Versi 2 | Alasan |
|---|---|---|---|
| Desimal | 8 | **18** | Di Solidity `1 ether` selalu 10^18 unit. Dengan 8 desimal itu berarti 10 miliar KISI, 10x total suplai |
| Hosting web | Railway + Caddy | **Cloudflare Workers** | File statis gratis tanpa batas request, satu platform dengan signaling |
| Porsi 30% | Hadiah node aktif | **Kas komunitas** | Uptime dan relay bisa dipalsukan ribuan node palsu di satu mesin |
| Light node | Ikuti semua finalisasi | **Bukti final sesuai kebutuhan** | Mengikuti semuanya butuh ±80 MB/hari |
| Epoch testnet publik | 1 jam | **6 jam** | Setiap epoch menambah ±97 KB untuk light node |
| Hash | Terbuka | **SHA3-256** | Sekeluarga dengan hash di dalam ML-DSA dan EVM |
| Hybrid Ed25519 | Terbuka | **Tidak** | `sig_type` sudah memberi jalan ganti algoritma |
| Layanan Android | Foreground service | **Tipe `specialUse`** | Tipe `dataSync` dibatasi 6 jam per 24 jam |
| Android Gradle Plugin | 9.6.0 | **9.5.3** | 9.6.0 baru rilis kandidat |

## 1. Tujuan

- Buka web atau APK, lalu langsung menjadi node
- Transaksi ditandatangani dengan algoritma post-quantum
- Ringan di HP dan bisa dimulai tanpa modal
- Mendukung smart contract Solidity (tahap lanjut)

Di luar cakupan awal: bridge, listing exchange, MetaMask, agregasi signature.

### Batas klaim "post-quantum"

Yang post-quantum adalah tanda tangan transaksi, blok, dan suara. Yang belum tentu:

- **Enkripsi antar node belum post-quantum.** Versi `webrtc` yang dirilis memakai DTLS 1.2 dengan ECDHE biasa. DTLS 1.3 dengan X25519MLKEM768 sudah dikerjakan di hulu, tetapi belum dirilis. Data rantai memang publik dan keasliannya dijamin tanda tangan, jadi dampaknya terbatas pada privasi lalu lintas.
- **Alamat 20 byte.** Dipertahankan demi EVM. Margin keamanannya terhadap pencarian tabrakan lebih kecil daripada hash 32 byte.

## 2. Stack

| Bagian | Pilihan |
|---|---|
| Inti (konsensus, validasi, kripto) | Rust: native untuk Android dan server, WASM untuk web |
| Signature | `ml-dsa` (ML-DSA-44), versi dikunci tepat |
| Pembanding di test | `fips204`, vektor NIST ACVP dan Wycheproof |
| Hash | SHA3-256 |
| Serialisasi | `borsh`, karena hasil byte-nya kanonik |
| Wallet | `bip39` (24 kata), `argon2` (Argon2id), `chacha20poly1305`, `bech32` |
| State tree | `jmt` (Jellyfish Merkle Tree) dengan hasher SHA3-256 |
| Smart contract | `revm` + precompile verifikasi ML-DSA |
| Web | SvelteKit 3 (`adapter-static`) |
| Alat web | Bun untuk memasang paket, build, pengujian, dan deploy. Tanpa Node.js |
| APK | Kotlin, Jetpack Compose, UniFFI, foreground service `specialUse` |
| P2P | WebRTC DataChannel; WSS untuk node server |
| Hosting web dan signaling | Cloudflare Workers + Durable Objects |
| Relay NAT | TURN Cloudflare (1.000 GB pertama per bulan gratis) |
| Penyimpanan | Memori + IndexedDB (web), SQLite (Android dan server) |

Catatan:

- `ml-dsa` menyatakan sendiri **belum pernah diaudit independen**. Ini alasan utama proyek tidak boleh memegang nilai nyata.
- `jmt` memakai `digest` 0.10, sedangkan `sha3` 0.12 memakai 0.11. Trait `SimpleHasher` ditulis manual, dan `jmt` dibungkus trait sendiri supaya bisa diganti.
- API crate `webrtc` belum stabil, jadi hanya kode koneksi yang boleh memakainya. Protokolnya (`net/`) tidak tahu lewat apa pesan dikirim: browser memakai `RTCPeerConnection`, server memakai WebSocket, Android memakai crate itu.
- Pesan `webrtc` dibatasi 64 KB secara bawaan. Kedua sisi menyetel 256 KB, dan crate `rtc` dikunci di versi yang sama.
- `revm` dipakai **tanpa fitur apa pun** di semua target, supaya native dan WASM menjalankan kode yang sama.
- IndexedDB bersifat async, sedangkan `core/` sinkron. Node web menyimpan data kerja di memori, lalu menulis perubahan setiap blok dalam satu transaksi. Kalau browser menolak menulis, node berhenti menyimpan sampai dibuka ulang, supaya isi disk tidak pernah setengah jadi.

### Kenapa tetap ML-DSA-44

ML-DSA-44 punya ukuran terkecil (signature 2.420 byte, public key 1.312 byte), dan bandwidth adalah hambatan utama rantai ini. ML-DSA-65 menurunkan kapasitas dari 38 menjadi ±28 transaksi per blok dan menaikkan data voting ±35%.

Konsekuensi yang diterima:

- Android 17 Keystore hanya mendukung ML-DSA-65 dan 87. Kunci 44 dibungkus kunci AES dari Keystore, jadi kunci sempat berada di memori aplikasi saat menandatangani.
- Draft EIP-8051 (precompile ML-DSA) juga hanya mencakup 65 dan 87. Precompile Kisinode memakai alamat sendiri.
- `sig_type = 2` dicadangkan untuk ML-DSA-65.

## 3. Peran node

| Peran | Perangkat | Tugas |
|---|---|---|
| Light node | Web, APK | Header, bukti finalitas, wallet |
| Validator | APK `arm64-v8a`, PC, VPS | Validasi, usul blok, voting |
| Archive / bootstrap | PC atau VPS | Riwayat penuh, pintu masuk jaringan |

Bukti final sudah ada sejak Tahap 4, tetapi node di browser untuk sementara masih **memeriksa penuh setiap blok** sejak blok pertama, lalu hanya menyimpan state terkini dan 1.000 blok terakhir. Itu cukup untuk jaringan uji kecil. Node baru harus menemukan minimal satu server yang menyimpan semua blok, sampai ada snapshot (Tahap 7).

### Cara light node tetap ringan

Rencana untuk Tahap 7. Satu sertifikat dengan 32 validator berisi 22 suara, yaitu ±53 KB. Kalau setiap slot berisi blok, mengambil semuanya menghabiskan ±760 MB/hari. Maka:

1. Header diikuti **tanpa sertifikat**. Setiap header memuat hash header sebelumnya, jadi satu sertifikat mengesahkan semua header di belakangnya.
2. Sertifikat diambil tiap 10 menit, atau segera saat pengguna menunggu transaksinya sendiri.
3. Bukti pergantian validator diambil sekali per epoch.

Totalnya ±12 MB/hari jika terus terbuka.

## 4. Parameter

Semua nilai ini masuk ke genesis, bukan ditulis mati di kode. Kecuali lama slot, semuanya bisa diganti lewat [upgrade](CONSENSUS.md#aturan-yang-bisa-diperbarui) tanpa mengulang jaringan.

| Parameter | Nilai |
|---|---|
| Waktu slot | 6 detik |
| Ukuran blok maks. | 100 KB (termasuk signature transaksi, tidak termasuk sertifikat) |
| Kapasitas | 38 transfer per blok, 6,3 TPS. Transaksi pertama sebuah akun membawa public key: ±25 per blok |
| Gas limit | maks. 30 juta per blok, target 15 juta. Di server: ±100 ms per blok penuh (native) |
| Harga ukuran | 300 gas per byte (= batas gas dibagi ukuran blok) |
| Biaya dasar terendah | 10^-9 KISI per gas, jadi satu transfer ±0,0008 KISI |
| Precompile ML-DSA-44 | 35.000 gas. Fungsi bawaan lain: [CONTRACTS.md](CONTRACTS.md#fungsi-bawaan) |
| Validator | maks. 32, cadangan 8-16. Jaringan uji: 4 |
| Finalisasi | setiap blok, biasanya di bawah 2 detik setelah diusulkan |
| Epoch | devnet 10 menit, testnet publik 6 jam |
| Checkpoint tepercaya / unbonding | 14 hari / 21 hari (usul) |
| Desimal KISI | 18 |

### Biaya transaksi

Biaya dasar naik jika blok di atas target dan turun jika di bawahnya, paling banyak 1/8 per slot (seperti EIP-1559). Dua hal dibuat berbeda dari Ethereum:

- **Setiap byte dikenai gas.** Yang terbatas di rantai ini adalah ukuran blok. Dengan harga Ethereum, blok yang penuh berisi transfer hanya memakai 5% dari target gas, sehingga biaya justru turun saat jaringan padat.
- **Slot yang dilewati dihitung sebagai blok kosong.** Tanpa ini, biaya yang terlalu mahal tidak pernah turun: tidak ada transaksi, tidak ada blok, tidak ada perubahan.

Biaya tidak dibakar. 30% masuk kas komunitas dan sisanya ke pengusul blok (dibagi ke semua staker mulai Tahap 6).

Saldo disimpan sebagai `u128`. Di JavaScript **wajib** `BigInt`, dan di JSON selalu berupa string.

## 5. Konsensus

Aturan lengkapnya ada di **[CONSENSUS.md](CONSENSUS.md)**. Ringkasnya:

- **Setiap blok disetujui lebih dari 2/3 validator sebelum dicatat**, jadi blok yang tercatat langsung final. Rantai tidak pernah bercabang dan tidak ada blok yang dibatalkan.
- Satu slot adalah satu ronde: usul, *prevote*, *precommit*. Aturannya mengikuti Tendermint.
- Suara mengikuti stake. Kalau pemilik 1/3 suara atau lebih mati, rantai berhenti sampai mereka kembali. Ini pilihan yang disengaja: berhenti, bukan bercabang.
- Tanpa transaksi tidak ada usulan dan tidak ada suara.
- Aturan dan daftar validator bisa diganti di slot tertentu tanpa mengulang jaringan.

Rancangan sebelumnya memisahkan produksi blok dari finalisasi tiap 10 blok (mirip GRANDPA). Itu diganti pada 24 Desember 2026, karena memaksa setiap node, termasuk browser dan nanti EVM, bisa membatalkan blok yang sudah dijalankan.

**Validator.** Dipilih setiap jam menurut stake, paling banyak 16. Yang curang didenda 5% dan dikeluarkan, yang mati keluar dari daftar sampai kembali. Aturannya ada di [STAKING.md](STAKING.md). Sebelum pemilihan pertama, 4 validator dari genesis yang memutuskan.

**Penyebaran blok.** Blok dan usulan dikirim sebagai header dan daftar hash transaksi (*compact block*), lalu penerima meminta transaksi yang belum dimiliki. Mengirim blok utuh memakan 1-2,5 detik per lompatan di jaringan seluler yang buruk.

Status transaksi: **Menunggu -> Final**.

### Protokol antar node

Kode: `net/`. Crate ini hanya memutuskan apa yang dikirim, tanpa membuka koneksi atau membaca jam, sehingga kode yang sama dipakai untuk WebSocket, WebRTC, dan simulasi.

- **Perkenalan** memuat hash genesis, sidik jari aturan yang berlaku, dan header terbaru **beserta sertifikatnya**. Tanpa bukti itu, siapa pun bisa mengaku punya rantai lebih panjang, dan validator akan berhenti mengusul untuk menunggunya.
- **Mengejar ketinggalan:** paling banyak 16 blok per permintaan dari satu node, didahului header dan satu sertifikat yang mengesahkan semuanya. Perkenalan juga memuat blok tertua yang masih disimpan, karena browser dan HP melupakan blok lama. Node baru hanya meminta dari node yang masih punya semuanya. Node yang diam lebih dari 10 detik diputus, lalu dicoba node lain.
- **Transaksi:** ditawarkan lewat ID, dan hanya diminta dari satu node sekaligus.
- **Pelanggaran** (tanda tangan palsu, pesan rusak, blok dari masa depan) memutus koneksi dan memblokir IP-nya 10 menit.
- **Usulan dan suara** hanya dikirim ke node server. Yang milik orang lain ditawarkan lewat hash dulu. Browser menerima blok yang sudah final beserta sertifikatnya.
- **Suara yang datang terlalu awal** (untuk blok sesudah berikutnya) ditahan sebentar sampai blok sebelumnya selesai.

### Node di browser

Kode: `chain/src/recent.rs`, `wasm/`, `web/src/lib/`, `web/worker/`.

- Node berjalan di Web Worker. Halaman hanya memegang koneksi, karena worker tidak punya WebRTC.
- **Signaling** ada di Worker yang sama dengan situsnya (`/api/signal`), satu Durable Object per jaringan. Isinya hanya perkenalan antar browser. Tidak ada yang disimpan, dan blok maupun transaksi tidak pernah lewat sini.
- Setiap browser mencari 4 browser lain dan menerima paling banyak 8.
- **Peta** memakai kota dari alamat IP yang diberikan Cloudflare, dibulatkan ±10 km, dan hanya untuk node yang mengizinkan. Node server belum ikut tampil.
- Hanya satu tab yang menjalankan node. Tab lain bisa mengambil alih.
- Kiriman yang belum masuk blok disimpan dan dilanjutkan saat Kisinode dibuka lagi.
- Password diminta di setiap kiriman, jadi kunci tidak pernah tinggal di memori.
- Situs memakai Content Security Policy: hanya skrip miliknya sendiri yang boleh jalan.

Batasan yang diketahui:

- Jam perangkat yang tertinggal lebih dari satu slot membuat blok sah terlihat dari masa depan, sehingga node tidak bisa menyusul.
- Dua browser di balik NAT ketat butuh TURN, yang belum dipasang. Mereka tetap bisa lewat server.

### Kembali online setelah lama offline

Aplikasi membawa checkpoint tepercaya. Node yang offline kurang dari 14 hari mengejar lewat bukti pergantian validator per epoch, paling banyak ±5,5 MB. Lebih lama dari itu, node meminta checkpoint baru dari rilis aplikasi. Masa checkpoint harus lebih pendek dari masa unbonding, supaya validator lama yang curang masih bisa dihukum.

## 6. Transaksi dan wallet

Kode: `core/src/transaction.rs`, `core/src/address.rs`, `core/src/amount.rs`, `core/src/wallet/`.

### Transaksi

| Bagian | Isi | Disimpan |
|---|---|---|
| Badan (117 byte untuk transfer) | `chain_id`, `nonce`, pengirim, `gas_limit`, `max_fee_per_gas`, `max_tip_per_gas`, aksi | Selamanya |
| Saksi (2.422 byte) | Signature, dan public key hanya di transaksi pertama sebuah akun | Dipangkas setelah final |

- Aksi: `Call` (transfer atau panggil kontrak), `Create` (deploy kontrak), `RotateKey` (ganti kunci). Aksi staking ditambah di Tahap 6.
- ID transaksi adalah hash dari badan saja, dan ID itulah yang ditandatangani. Node yang sudah memangkas signature tetap bisa menghitungnya.
- Setiap transaksi hanya punya satu bentuk byte yang sah. Public key **wajib ada** jika ledger belum mengenalnya, dan **wajib tidak ada** jika sudah, supaya orang lain tidak bisa mengubah ukuran transaksi.
- `chain_id` dan `nonce` mencegah transaksi dipakai ulang di jaringan lain atau dua kali.
- `sig_type` menjadi byte pertama public key dan signature (1 = ML-DSA-44, 2 = cadangan ML-DSA-65). Algoritma tak dikenal langsung ditolak saat dibaca.
- Setiap jenis tanda tangan memakai `context` FIPS 204 berbeda (`KISI-v1/tx`, `/block`, `/prevote`, `/precommit`, `/contract`), sehingga prevote tidak bisa dipakai sebagai precommit.
- Ukuran maksimal satu transaksi 64 KB, cukup untuk kontrak terbesar yang diizinkan EVM.

### Alamat dan nominal

- Alamat 20 byte dari hash public key **pertama**, sehingga kunci bisa diganti tanpa mengganti alamat.
- Ditulis dalam Bech32m: `kisi1...` (43 karakter). Checksum-nya selalu menangkap sampai 4 karakter salah ketik, dan awalan `kisi` mencegah tertukar dengan alamat blockchain lain. Bentuk `0x...` dipakai di dalam kontrak dan alat Ethereum. Wallet, CLI, dan RPC menerima keduanya; jika huruf besar dan kecil dicampur, harus cocok dengan EIP-55.
- Nominal dibaca dan ditulis sebagai desimal biasa (`1.5`). Koma, tanda, dan pemisah ribuan ditolak di `core/`; tampilan Indonesia menerjemahkannya lebih dulu.

### Smart contract

Kode: `core/src/evm/`. Cara memakai dan semua perbedaannya dari Ethereum ada di [CONTRACTS.md](CONTRACTS.md).

- `revm` dengan aturan `OSAKA` yang ditulis eksplisit. Hanya dua langkahnya diganti: gas awal (memakai harga per byte kita) dan imbalan pengusul (dibayar di akhir blok, seperti transaksi lain).
- Kontrak berlaku mulai sebuah upgrade, jadi hash genesis tidak berubah. Transfer biasa tidak melewati EVM, dan hasilnya terbukti sama.
- State kontrak ada di tree yang sama: `Code(alamat)` dan `Storage(alamat, slot)`. Slot yang kosong dihapus, bukan disimpan sebagai nol.
- Status, gas, dan event setiap transaksi di-hash menjadi `results_root`. Alasan kegagalan disimpan node, tetapi bukan bagian dari konsensus.
- Transaksi kontrak baru dimasukkan kalau **batas** gasnya masih muat di blok, karena pemakaian sebenarnya baru diketahui setelah dijalankan.

### Wallet

- Seed phrase 24 kata Inggris (BIP-39). Semua kunci diturunkan darinya, jadi 24 kata itu adalah backup yang lengkap, termasuk kunci hasil rotasi.
- **Passkey (web).** Wallet bisa dibuat tanpa password. 24 katanya diturunkan dari rahasia 32 byte di dalam passkey: `SHA3-256(tag, keluaran PRF)`. Lihat [Passkey](#passkey) di bawah.
- Penurunan kunci: `SHA3-256(tag, seed BIP-39, sig_type, nomor akun, nomor rotasi)`. Tidak ada penurunan dari public key seperti BIP-32, karena ML-DSA tidak mendukungnya dengan aman. Akibatnya kata yang sama **tidak** membuka akun di wallet blockchain lain, dan sebaliknya.
- Brankas (web dan ekspor file): Argon2id 64 MiB, 3 putaran, lalu XChaCha20-Poly1305. Password minimal 8 karakter. Biaya Argon2 tersimpan di brankas, sehingga bisa dinaikkan nanti tanpa merusak brankas lama.
- Android: kunci dibungkus Keystore (Tahap 9).

`core/` tidak pernah membaca jam atau angka acak. Nilai seperti itu diberikan pemanggil, supaya hasilnya sama di semua target.

### Passkey

Passkey memberi 32 byte rahasia lewat ekstensi PRF dari WebAuthn, dan hanya setelah pemiliknya mengonfirmasi dengan sidik jari, wajah, atau PIN. Rahasianya sama di setiap perangkat yang mendapat salinan passkey itu.

| Cara | Asal 24 kata | Di perangkat baru |
|---|---|---|
| Buat wallet dengan passkey | Diturunkan dari passkey | Pilih "Masuk dengan passkey", atau ketik 24 kata |
| Beralih dari password ke passkey | Sudah ada sebelumnya | Tetap 24 kata. Passkey hanya membuka wallet di browser itu |

- **Cloud-nya milik penyimpan passkey** (iCloud Keychain, Google Password Manager, atau pengelola password lain). Kisinode tidak menyimpan apa pun di server.
- **24 kata tetap cadangan utama.** Passkey yang terhapus tidak bisa dibuat ulang. Karena itu beranda mengingatkan sampai kata-katanya pernah dibuka.
- **Tahan kuantum.** PRF adalah HMAC-SHA-256. Tanda tangan passkey (ES256) tidak tahan kuantum, tetapi tidak dipakai untuk apa pun di sini. Enkripsi sinkronisasi di pihak Apple atau Google di luar kendali kita.
- Masukan PRF (`KISI-v1/passkey`) dan cara penurunannya **tidak boleh berubah**. Nilainya dikunci di `core/tests/wallet.rs`, dan sudah dicocokkan dengan implementasi Python terpisah.
- Byte pertama user id passkey membedakan kedua cara di tabel, supaya passkey yang hanya pembuka tidak menghasilkan wallet kosong yang membingungkan.
- Dukungan PRF bergantung pada browser **dan** penyimpan passkey. Kalau tidak ada, aplikasi menyarankan 24 kata.

## 7. Tokenomics

- Total: 1.000.000.000 KISI, habis dalam 40 tahun
- `reward(n) = 101.500.000 x 0,9^(n-1)`, n = 1..40
- Porsi 70% untuk staker, 30% untuk **kas komunitas** (faucet dan misi edukasi). Fee dibagi sama
- Satu tahun adalah 365 hari sungguhan, dihitung dari slot sejak pemilihan pertama

| Tahun | Reward (juta) | Total keluar |
|---|---|---|
| 1 | 101,50 | 10,2% |
| 5 | 66,59 | 41,6% |
| 10 | 39,32 | 66,1% |
| 20 | 13,71 | 89,2% |
| 40 | 0,67 | 100% |

**Cara menghitung.** Rumus langsung meluap dari `u128` di hitungan antara. Maka:

- Tahun ke-40 membayar semua yang tersisa. Karena genesis sudah berisi 1 juta KISI, tahun itu lebih kecil dari rumusnya (0,67 juta, bukan 1,67).
- Fungsi emisi kumulatif `E(slot)` dihitung dari jadwal itu. Reward satu rentang adalah `E(akhir) - E(awal)`.
- Karena berbasis slot, slot kosong tidak memperpanjang jadwal dan total selalu tepat 1 miliar.
- Reward yang tidak terambil validator offline masuk kas komunitas.

**Hadiah untuk node non-staker** menjadi eksperimen terpisah. Belum ada cara yang mencegah node palsu tanpa deposit atau identitas, jadi jangan dijanjikan ke pengguna.

## 8. Penyimpanan dan data

Asumsi: 100 ribu transaksi per hari (±7 per slot, jadi semua slot berisi blok) dan 32 validator.

| Data | Perkiraan |
|---|---|
| Transaksi | 7,6 GB per 30 hari |
| Suara, setiap suara sampai sekali | 68 GB per 30 hari |
| Header | 0,1 GB per 30 hari |
| Suara dengan 4 validator | 8,5 GB per 30 hari |
| Disimpan server: sertifikat tiap 16 blok | 1,4 GB per 30 hari, bisa dipangkas |
| Arsip setelah pruning | ±9 GB per tahun, belum termasuk state |

- **Suara setiap blok lebih mahal** daripada rancangan lama (7 GB, saat finalisasi hanya tiap 10 blok). Untuk server itu masih wajar, tetapi untuk validator di HP terlalu banyak. Sebelum validator HP dibuka, salah satu dari ini harus dipilih: slot lebih panjang, validator lebih sedikit, atau HP hanya menjadi light node.
- HP validator: sekitar 100-250 MB dengan pruning, **selama jumlah akun di bawah ±100 ribu**. Setiap akun menyimpan public key 1.312 byte, jadi 100 ribu akun sudah ±140 MB.
- Karena itu pembuatan akun butuh deposit kecil yang kembali saat akun dihapus.
- Memproses satu blok penuh transfer, termasuk menulis ke SQLite dengan 100 ribu akun: ±9 ms di server. Blok penuh kontrak: ±0,1 detik untuk kebanyakan isi, paling lama ±0,4 detik.
- Hasil dan event setiap transaksi ikut disimpan. Di browser hanya untuk blok yang masih ada, ditambah transaksi milik pengguna.
- Transaksi yang masih menunggu hanya ada di memori. Jika node mati, pengirim harus mengirim ulang.
- Mulai Tahap 6 suara disebar dengan pola "tawarkan dulu, kirim jika diminta", supaya tidak terkirim berulang.

## 9. Risiko

| Risiko | Mitigasi |
|---|---|
| Sybil pada kas komunitas | Batas klaim faucet per perangkat, Turnstile di web |
| Banyak HP offline | Cadangan validator, node jangkar, pemulihan bobot |
| Blok yang sengaja dibuat berat | Harga gas mengikuti waktu sebenarnya di Rust dan WASM, diukur ulang setiap kali `revm` diperbarui |
| Chain split | Satu verifier di semua target, digest hasil dipin di test, `fips204` sebagai pembanding, aturan suara dicoba di semua urutan kejadian |
| 1/3 validator mati | Rantai menunggu, tidak bercabang. Validator tersebar di beberapa penyedia |
| Bug library kripto | Versi dikunci tepat, `cargo audit` di CI, `sig_type` |
| `webrtc` berubah atau tidak cocok di HP | Lolos di Chromium ([Tahap 0b](PHASE-0B.md)); dibungkus trait `Transport`, diuji di HP bersama APK |
| Kuota boros | Validator pakai Wi-Fi, pengguna lain light node |
| Terpusat di server sendiri | Batasi porsi validator milik tim |
| Play Store menolak | Jalur utama APK langsung (bagian 14) |
| Hukum | Tidak menjanjikan keuntungan; cek aturan OJK sebelum diperdagangkan |

## 10. Tahapan

| Tahap | Isi | Selesai jika |
|---|---|---|
| 0 | Benchmark ML-DSA di HP dan browser | Waktu sign/verify tercatat di minimal 1 HP kelas bawah dan 1 kelas menengah |
| 0b | Uji risiko: `webrtc` native ke Chromium, `revm` dan `jmt` di wasm32 | **Selesai**, lihat [hasilnya](PHASE-0B.md) |
| 1 | Wallet dan transaksi | **Selesai**: vektor ACVP dan Wycheproof lulus di native dan WASM |
| 2 | Ledger 1 node | **Selesai**: state root sama di native, WASM, dan SQLite |
| 3a | P2P antar node server | **Selesai**: node baru mengejar seluruh rantai, transaksi dan blok menyebar lewat node perantara |
| 3b | Node di browser | **Selesai**: browser yang hanya punya WebRTC mengejar seluruh rantai dari browser lain, dan wallet web mengirim koin |
| 4a | Aturan yang bisa diperbarui | **Selesai**: simulasi melewati upgrade, node lama berhenti rapi lalu menyusul setelah diperbarui |
| 4b | Banyak validator dan finalisasi | **Selesai**: simulasi deterministik lulus (node mati, jaringan pecah, validator curang), dan 4 validator asli tetap jalan saat 1 dimatikan ([hasil](BENCHMARK.md#jaringan-asli)) |
| 5 | `revm`, Solidity, dan RPC | **Selesai**: ERC-20 dibuat dari web, dikirim ke orang lain, dan terbaca lewat `viem` dan `ethers` ([cara pakai](CONTRACTS.md)) |
| 6 | Staking, reward, slashing, faucet | Total emisi simulasi 40 tahun tepat 1B: **lulus**. Berlaku di jaringan uji sejak slot 4800 ([aturannya](STAKING.md)). Sisanya: pemilihan pertama, yang menunggu 100.000 KISI dititipkan |
| 7 | Explorer publik, snapshot, Chainlist | Berjalan 30 hari, pemakaian data terukur |
| 8 | Audit dan evaluasi | Temuan kritis ditutup |
| 9 | APK Android | 2 browser + 1 HP sinkron |

Tahap 0b ditarik ke depan karena kegagalannya mengubah arsitektur, bukan sekadar kode. APK (dulu 3c) digeser ke akhir pada 24 Desember 2026, dan Solidity (dulu 7) ditarik ke depan, supaya chain stabil dulu.

## 11. Keputusan yang masih terbuka

Diputuskan di Tahap 6 (25 Desember 2026):

- Stake minimum validator 1.000 KISI, penarikan menunggu 7 hari
- Validator hanya di PC dan server. HP dan browser memeriksa semua blok dan bisa menitipkan stake
- Deposit akun dan hadiah untuk node tanpa stake ditunda, karena belum ada cara yang mencegah node palsu

Masih terbuka: masa checkpoint (Tahap 7), yang harus lebih pendek dari 7 hari.

Harus diputuskan sebelum wallet dirilis ke publik: domain tetap (bagian 15).

## 12. Aturan pengerjaan

- Komentar kode ditulis dalam bahasa Inggris
- Git pull dan commit hanya dilakukan di Claude Cloud
- Riset dan pencarian kode memakai code-review-graph

## 13. Versi

Dicek langsung di registry resmi pada 23 Desember 2026 (UTC). Cek ulang saat setup tiap bagian, lalu kunci.

| Alat | Versi |
|---|---|
| Rust | 1.100.1 |
| `ml-dsa` / `fips204` | 0.1.3 / 0.5.2 |
| `sha3` / `borsh` / `jmt` | 0.12.0 / 1.9.0 / 0.12.0 |
| `argon2` / `chacha20poly1305` | 0.6.0 / 0.11.0 |
| `bip39` / `bech32` | 3.0.0 / 0.12.0 |
| `revm` | 43.0.3 |
| `webrtc` / `tokio-tungstenite` | 0.21.5 / 0.30.0 |
| `rusqlite` / `axum` | 0.44.0 / 0.8.9 |
| `solc` / OpenZeppelin | 0.8.39 / 5.6.1 |
| `viem` / `ethers` | 2.58.15 / 6.18.0 |
| `wasm-bindgen` / `uniffi` | 0.2.130 / 0.33.0 |
| SvelteKit / Svelte / adapter-static | 3.7.0 / 5.63.0 / 4.0.2 |
| Android Gradle Plugin | 9.5.3 |
| Gradle | 9.9.4 |
| Kotlin | 2.5.0 |
| Compose BOM / JNA | 2026.12.00 / 5.19.1 |
| NDK | r28 atau lebih baru |

`fips204` minimal 0.5.2 karena versi itu menutup RUSTSEC-2026-0682 dan RUSTSEC-2026-0707.

## 14. Build dan distribusi APK

Output: `arm64-v8a`, `armeabi-v7a`, dan universal (kedua ABI ARM). Build debug menambah `x86_64` untuk emulator. `armeabi-v7a` hanya menjadi light node.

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

`proguard-rules.pro` (UniFFI memakai JNA):

```
# Keep JNA and generated bindings, which are accessed by reflection
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-dontwarn java.awt.**
```

R8 tidak mengecilkan library native Rust. Ukurannya diatur di `Cargo.toml`, dan pilihan `opt-level` mengikuti hasil [BENCHMARK.md](BENCHMARK.md). Jangan memakai `panic = "abort"`: UniFFI menangkap panic Rust lewat unwinding, dan tanpa itu aplikasi langsung mati.

### Aturan Android yang memengaruhi desain

- **Foreground service.** Tipe `dataSync` dibatasi 6 jam per 24 jam untuk aplikasi dengan target Android 15 ke atas. Validator memakai `specialUse`, yang tidak punya batas waktu di dokumentasi, tetapi alasannya ditinjau Google jika aplikasi masuk Play.
- **Halaman memori 16 KB.** Wajib untuk library 64-bit. NDK r28 ke atas sudah sesuai secara bawaan.
- **Verifikasi developer.** Berlaku di Indonesia sejak 30 September 2026 untuk toko yang berpartisipasi. FAQ Google menyebut sideload langsung belum kena dan menyusul secara global pada 2027, sementara halaman akun terbatas menulis lebih ketat. Cek ulang sebelum rilis.
- **Akun *limited distribution*.** Gratis, tanpa kartu identitas, maksimal 50 perangkat. Cukup untuk testnet awal. Akun penuh $25.
- **Play Store.** Melarang mining di perangkat dan tidak menyebut staking atau validasi, jadi lolos review tidak bisa dipastikan.

## 15. Deploy

| Bagian | Tempat | Batas gratis |
|---|---|---|
| Web | Workers static assets, `kisinode.kevincode.space` | Request tanpa batas |
| Signaling | Worker + Durable Objects | 100 ribu request/hari; 20 pesan WebSocket masuk dihitung 1 request |
| Relay | TURN Cloudflare | 1.000 GB/bulan, lalu $0,05/GB |
| Indexer explorer | D1, atau addon PostgreSQL gratis di Northflank | D1: 100 ribu baris tulis/hari, 5 GB. Northflank: 1 addon |
| Validator 1 | Railway, Singapura, `node.kevincode.space` | Tidak ada, bayar sesuai pemakaian (±$0,1 per bulan) |
| Validator 2 | Northflank, Eropa Barat, `node2.kevincode.space` | 1 proyek, 2 layanan, tetapi hanya 1 volume |
| Validator 3 | Railway, Amerika Barat, `node3.kevincode.space` | Sama seperti validator 1 |
| Validator 4 | Railway, Amsterdam, `node4.kevincode.space` | Sama seperti validator 1 |
| RPC publik | Northflank, `rpc.kevincode.space` | Layanan kedua, tanpa volume |
| Faucet | Worker `kisinode-faucet` + Durable Object + Turnstile, `faucet.kevincode.space`. Kodenya di repo privat `ikhsan0x/kisinode-faucet` | Sama seperti signaling |

- Signaling **wajib** memakai WebSocket hibernation. Tanpa itu, koneksi yang diam tetap memakan kuota durasi.
- Worker hanya mempertemukan peer; data blok lewat WebRTC.
- `web/static/network.json` menentukan jaringan yang dipakai situs: genesis, alamat server (`wss://`), dan server ICE. Mengganti genesis berarti memulai jaringan baru, dan semua saldo hilang.
- Jaringan uji sekarang berjalan sejak 24 Desember 2026 dengan empat validator. Ini jaringan kedua: jaringan pertama (satu validator, 4 blok) dihentikan di hari yang sama, dan semua saldo serta nonce-nya dibawa.
- **Yang membuat rantai berhenti:** dua validator mati bersamaan. Northflank atau satu region Railway yang mati tidak menghentikannya, tetapi Railway yang mati seluruhnya iya. Karena itu salah satunya sebaiknya pindah ke VPS.
- Validator dipasang dari `deploy/Dockerfile` dan dikunci ke satu commit, jadi push ke repo tidak memulainya ulang. **Perbarui satu per satu**, dan tunggu yang pertama menyusul sebelum lanjut ke berikutnya.
- Setiap validator membuat kuncinya sendiri di volume (`/data/v2`). Kunci itu tidak pernah keluar dari servernya. `start-validator key` mencetak kunci publiknya untuk dimasukkan ke genesis.
- `PEERS` berisi validator yang dihubungi. Dari setiap pasangan cukup satu yang menghubungi: 1 → 2, 2 → 3 dan 4, 3 → 1 dan 4, 4 → 1.
- Validator tanpa volume tidak boleh dipakai. Setelah restart ia lupa suaranya dan bisa memilih dua blok berbeda. Node biasa (`join-network`) aman tanpa volume, karena bisa mengunduh ulang rantainya.
- Kontrak berlaku sejak slot 2498 (25 Desember 2026, 08.30 WIB), lewat upgrade pertama jaringan ini.
- Staking berlaku sejak slot 4800 (25 Desember 2026, 12.20 WIB), lewat upgrade kedua.
- **Kunci wallet faucet hanya ada di Durable Object-nya.** Alamatnya tertulis di aturan jaringan, jadi menghapus objek itu berarti mengganti alamat lewat upgrade.
- **RPC publik bukan validator.** Ia node biasa (`join-network --rpc 0.0.0.0:8545`), supaya permintaan yang berat tidak pernah memperlambat pemungutan suara.
- Tiap host menulis alamat asli pengunjung di header yang berbeda: Railway `X-Real-IP`, Northflank `X-Envoy-External-Address`. Pilih dengan `--behind-proxy=HEADER`, dan pastikan host itu menimpa nilai kiriman pengunjung.
- **Domain tetap harus diputuskan sebelum wallet dirilis ke publik.** Browser mengikat data ke alamat situs, jadi pindah domain berarti setiap pengguna memulihkan wallet dari seed phrase. Passkey terikat lebih kuat lagi: di domain baru passkey lama tidak bisa dipakai sama sekali, sehingga hanya 24 kata yang menolong.
- Satu transaksi menulis 3-4 baris di D1 (tabel dan indeks), jadi paket gratis cukup untuk ±25-33 ribu transaksi per hari. Di atas itu perlu Workers Paid ($5/bulan).

### Memindahkan validator ke VPS

**Dengan stake, langkah 2 menjadi lebih penting:** dua mesin dengan wallet yang sama bisa kehilangan 5% stake dan tempatnya selamanya. Program mencoba mencegahnya (lihat [STAKING.md](STAKING.md#hukuman)), tetapi jangan mengandalkannya.

Semua yang membedakan sebuah validator ada di volumenya, di `/data/v2`: wallet (`validator.kisi`), password-nya (`password`), genesis, seluruh blok, dan catatan suaranya.

1. Di VPS: `docker build -f deploy/Dockerfile -t kisinode .`
2. Matikan layanan di Railway. **Dua validator dengan wallet yang sama tidak boleh menyala bersamaan**, karena keduanya bisa memilih blok berbeda di waktu yang sama. Tiga validator lain menjaga rantai tetap jalan selama pemindahan.
3. Salin seluruh isi `/data` ke VPS, misalnya ke `/srv/kisinode`. `chain.sqlite` harus disalin bersama berkas `-wal` dan `-shm` kalau ada.
4. Jalankan: `docker run -d --restart always -v /srv/kisinode:/data -p 127.0.0.1:5475:5475 -e PEERS="wss://node2.kevincode.space wss://node3.kevincode.space" kisinode`
5. Pasang proxy TLS di depannya yang mengisi `X-Real-IP` dengan alamat pengunjung. Nilai kiriman pengunjung harus ditimpa, karena pemblokiran memakai alamat itu.
6. Arahkan alamat lamanya, misalnya `node.kevincode.space`, ke VPS. Situs dan wallet pengguna tidak perlu diubah.

Langkah 2 sampai 4 pernah diuji di container lokal dengan versi satu validator: rantai utuh setelah dimatikan paksa, dan validator lanjut dari salinan datanya.

## 16. History per node

Semua node memakai chain yang sama; hanya jumlah history yang berbeda.

| Node | Yang disimpan |
|---|---|
| HP validator | Transaksi dan header 24 jam, signature dan suara 1.000 blok terakhir, state terkini |
| HP biasa / web | Checkpoint final, header terbaru, transaksi sendiri |
| Explorer | 30 hari terakhir |
| Arsip (PC/VPS) | Semua sejak blok pertama |

Data lama diambil dari arsip dan dicocokkan dengan hash final.

Node web harus bisa sinkron ulang jika IndexedDB terhapus. Ini kejadian biasa: Safari menghapus data situs yang tidak disentuh selama 7 hari pemakaian, kecuali aplikasinya dipasang ke layar utama. Karena itu wallet web wajib mendorong backup seed phrase sejak awal.

## 17. Explorer dan full node

- Explorer internal: di web (SvelteKit) dan APK, membaca data lokal. Berisi TPS, median harga gas, isi blok, transaksi per menit, blok dan transaksi terbaru, halaman alamat, dan halaman validator. Semua dihitung dari blok yang tersimpan di perangkat, jadi di browser hanya mencakup blok terbaru
- **Arti angkanya.** TPS dihitung dari slot yang sudah selesai dalam 60 detik terakhir. Median harga gas (biaya dasar + tip) diambil dari ±100 transaksi terakhir, dan ditulis dalam Gwei: 1 Gwei = 0,000000001 KISI
- **Halaman validator** menampilkan blok, transaksi, biaya yang diterima, dan blok terakhir yang ia buat atau tanda tangani. Yang tidak muncul di 20 blok terakhir ditandai "Tidak terlihat". Tidak ada angka "slot terlewat", karena slot tanpa transaksi memang kosong
- Explorer publik: `/explorer`, data dari indexer D1 atau full node
- Full node: program Rust terpisah (`node/`, perintah `kisinode`) yang memakai `core/`. Menyimpan semua blok, dan state 1.000 blok terakhir
- API lokal: HTTP + JSON di `127.0.0.1:5474`. Nominal selalu string. JSON-RPC ala Ethereum ada di `/rpc`, tanpa batas laju
- `kisinode join` ikut jaringan uji publik tanpa persiapan, karena genesis dan alamat node sudah ada di dalam program (dari `web/static/network.json`)

### Benchmark jaringan

`kisinode bench` mengukur jaringan yang sedang berjalan: dari satu alamat sumber ke banyak alamat baru, lalu balik lagi.

- Alamat barunya diturunkan dari 24 kata wallet sumber, mulai nomor akun 1.000.000. Karena itu koin tidak bisa hilang: `--collect` menemukan dan mengembalikan sisa dari pengujian yang terputus.
- Batasnya sudah pasti dari aturan jaringan: 38 transfer per blok, atau 6,3 TPS. Kiriman pertama tiap alamat baru membawa public key, jadi hanya 25 per blok. Benchmark memastikan jaringan benar-benar mencapainya.
- Blok penuh menaikkan biaya dasar sampai 1/8 per blok. Di uji lokal, 52 blok penuh berturut-turut menaikkannya dari 1 ke 358 Gwei. Ini perilaku yang benar, dan turun lagi setelah sepi.
- Setiap alamat baru menambah ±1,4 KB state di semua node untuk selamanya. Untuk pengukuran lama, naikkan `--rounds`, bukan `--accounts`.
- VPS tidak wajib di awal: pengembangan dengan 2 browser + 1 HP, testnet kecil dengan PC, testnet publik dengan VPS

## 18. Struktur repo

```
core/       Rust: blocks, transactions, votes, crypto, wallet
consensus/  Rust: when to vote and what is final, no clock, network or storage
net/        Rust: peer-to-peer protocol, no sockets
chain/      Rust: blocks, state and waiting transactions of any node
node/       Rust: full node, local API, command line wallet
bench/      Rust: ML-DSA benchmark, native and browser
wasm/       Rust: browser bindings
web/        SvelteKit site and wallet, and the signaling Worker in web/worker
docs/       Plan and measurements
spikes/     Phase 0b risk checks, removed once the real code covers them
android/    Kotlin app                         (phase 9)
```

## 19. Identitas merek

**Slogan:** Post-quantum blockchain in your hand

**Deskripsi:** Kisinode is a lightweight, post-quantum blockchain where phones and browsers can be nodes. EVM-compatible smart contracts are on the roadmap. Built for education.

### Logo

Konsep: coin dengan satu heksagon (kisi/lattice) yang terbelah garis kisinya sendiri. Belahannya membentuk huruf K. Berkas: `web/src/lib/assets/logo.svg`.

| Elemen | Spesifikasi (grid 512 x 512) |
|---|---|
| Lingkaran | Pusat (256,256), radius 256, violet |
| Heksagon | Pusat (256,256), radius 194, sudut di atas, putih |
| Belahan | Lebar 34, dari pusat ke atas, bawah, kanan atas, dan kanan bawah |
| Sudut | Dibulatkan 5 |

- Jangan diregangkan, diputar, atau diberi bayangan
- Satu warna (ikon notifikasi, cetak): heksagonnya saja, tanpa lingkaran
- Ikon aplikasi: latar violet penuh, heksagon diperkecil ke 86% supaya berada di safe zone
- Sudah dibandingkan dengan 16 logo coin besar, tetapi **belum dicek ke merek dagang terdaftar**. Lakukan sebelum rilis publik

### Warna

| Peran | Gelap | Terang |
|---|---|---|
| Latar | #0B1020 | #F3F5FB |
| Panel | #141B31 | #FFFFFF |
| Teks | #E8ECF8 | #0B1020 |
| Aksi utama | #2EE6C5 | #0A7A68 |
| Blok | #2EE6C5 | #0E9F86 |
| Transaksi pengguna | #7C6CFF | #6554F0 |
| Logo | #6C5CFF | #6C5CFF |

Huruf: Atkinson Hyperlegible Next dan Mono, karena 0/O dan 1/l tidak tertukar. Itu penting untuk alamat dan 24 kata. Disajikan dari situs sendiri, bukan dari Google.

### Aplikasi

Design layar untuk web dan APK sudah disetujui. Yang perlu diingat saat membuatnya:

- **Kisi blok:** satu heksagon untuk satu slot 6 detik. Pengguna melihat kirimannya masuk blok, lalu final. Status "final" tampil sejak Tahap 4, karena sebelum itu belum ada finalitas.
- **Tab utama:** Beranda, Peta, Node, Jelajah. Pengaturan ada di pojok kanan atas.
- **Peta node** hanya sampai tingkat kota dan hanya memuat node yang mengizinkan. Pengaturannya **mati sejak awal**.
- **Koin uji** diambil sekali sehari dari kas komunitas (Tahap 6).
- **Menu bawah** ada di semua halaman setelah wallet dibuat, dan lebar semua halaman sama (480 px), termasuk explorer.
- **Hitung mundur** saat mengirim dihitung dari jadwal slot berikutnya ditambah 1 detik perjalanan, dan ditambah satu slot untuk setiap blok penuh yang mengantre di depan.
- **Kecepatan node** adalah waktu bolak-balik Ping dan Pong di protokol, diukur tiap 10 detik.
- **Tema** gelap, terang, atau ikut perangkat. **Bahasa** Indonesia dan Inggris; 24 kata rahasia selalu Inggris.
- **Ganti kunci** tidak menolong jika 24 kata yang bocor, karena kunci baru diturunkan dari kata yang sama. Tampilan harus menyarankan wallet baru.
- **Pembaruan di dalam aplikasi** hanya untuk APK yang diunduh langsung. Versi Play Store diperbarui lewat Play.

### Animasi pembuka (3 detik)

| Waktu (detik) | Gerakan |
|---|---|
| 0,0 - 0,8 | Lingkaran dan heksagon utuh muncul |
| 0,8 - 1,8 | Garis kisi membelah heksagon sampai huruf K terbaca |
| 1,8 - 2,4 | Teks "Kisinode" |
| 2,3 - 2,9 | Slogan |

- Implementasi: Jetpack Compose Canvas di APK (dikerjakan saat tahap pembuatan APK)
- Tampil setelah splash sistem Android, hanya saat cold start
- Hormati pengaturan pengurangan animasi

## 20. Sumber

Dibaca 23 Desember 2026.

- Kripto: [README `ml-dsa`](https://github.com/RustCrypto/signatures/blob/master/ml-dsa/README.md), [advisory `ml-dsa`](https://rustsec.org/packages/ml-dsa.html), [advisory `fips204`](https://rustsec.org/packages/fips204.html), [EIP-8051](https://eips.ethereum.org/EIPS/eip-8051)
- Android: [tipe foreground service](https://developer.android.com/develop/background-work/services/fgs/service-types), [batas waktu](https://developer.android.com/develop/background-work/services/fgs/timeout), [halaman 16 KB](https://developer.android.com/guide/practices/page-sizes), [verifikasi developer](https://developer.android.com/developer-verification), [ML-DSA di Android 17](https://blog.google/security/security-for-the-quantum-era-implementing-post-quantum-cryptography-in-android/), [kebijakan kripto Play](https://support.google.com/googleplay/android-developer/answer/13607354)
- Cloudflare: [static assets](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/), [Durable Objects](https://developers.cloudflare.com/durable-objects/platform/pricing/), [D1](https://developers.cloudflare.com/d1/platform/pricing/), [TURN](https://developers.cloudflare.com/realtime/turn/faq/)
- Jaringan dan light client: [crate `webrtc`](https://github.com/webrtc-rs/webrtc), [Tendermint Light Client](https://arxiv.org/abs/2010.07031)
- Web: [penyimpanan browser](https://web.dev/articles/storage-for-the-web), [panic di UniFFI](https://github.com/mozilla/uniffi-rs/blob/main/docs/manual/src/internals/rust_calls.md)
- Peta: garis pantai dari [Natural Earth](https://www.naturalearthdata.com) (domain publik)
