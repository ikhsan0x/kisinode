# Hasil benchmark ML-DSA-44

Tahap 0 dari [rencana](PLAN.md). **Status: belum selesai.** Satu HP sudah diukur dan lolos dengan jarak jauh, tetapi HP kelas bawah belum ada.

## Cara mengukur di HP

**Browser.** Buka <https://kisinode.kevincode.space/bench>, tekan Mulai, tunggu ±15 detik, lalu salin hasilnya.

**Native.** Unduh artefak `kisi-bench-<abi>` dari GitHub Actions, lalu dengan HP tersambung USB:

```bash
adb push kisi-bench /data/local/tmp/
adb shell chmod +x /data/local/tmp/kisi-bench
adb shell /data/local/tmp/kisi-bench
```

Matikan mode hemat baterai dan ukur saat HP tidak panas.

## Hasil di HP

Median dalam milidetik. Isi satu baris per perangkat.

| Perangkat | Cara | Sign | Verifikasi 1 blok | Bukti final |
|---|---|---|---|---|
| HP A: tipe belum dicatat, 6 inti, 8 GB, Android 17 | Browser (Chrome 159) | 0,54 | 4,5 | 1,6 |
| HP kelas bawah | Browser | | | |
| HP kelas bawah | Native | | | |

Dibanding batas di bawah, HP A 370x lebih cepat untuk sign, 130x untuk satu blok, dan 190x untuk bukti final. Median dan p95 hampir sama (4,55 dan 4,58 ms untuk satu blok), jadi hasilnya stabil.

Batas lulus yang diusulkan, untuk HP kelas bawah:

| Ukuran | Batas | Alasan |
|---|---|---|
| Verifikasi 1 blok penuh (39 transaksi) | 600 ms | 10% dari slot 6 detik |
| Verifikasi bukti final (22 suara) | 300 ms | Dikerjakan light node tiap 10 menit |
| Sign | 200 ms | Tidak terasa saat menekan Kirim |

## Hasil di server

Container cloud, Intel Xeon 2,10 GHz, 4 vCPU, 23 Desember 2026. **Mesin ini dipakai bersama**, dan ukuran yang sama bisa berbeda sampai 2x antar putaran. Pakai untuk membandingkan pengaturan, bukan untuk menebak kecepatan HP.

Native (median dan rentang dari 3 putaran, ms):

| Operasi | `opt-level = 3` | `opt-level = "z"` |
|---|---|---|
| Buat kunci | 0,11 (0,10-0,13) | 0,59 (0,55-0,66) |
| Sign | 0,41 (0,35-0,44) | 1,2 (1,0-1,3) |
| Verifikasi, kunci baru | 0,12 (0,08-0,12) | 0,42 (0,33-0,66) |
| Verifikasi, kunci tersimpan | 0,06 (0,05-0,06) | 0,14 (0,13-0,18) |
| Verifikasi 1 blok | 4,5 (4,2-4,6) | 17 (13-25) |
| Verifikasi bukti final | 1,3 (1,0-1,4) | 3,5 (2,0-3,5) |

WASM (V8 di Node 22, tiga varian bergantian dalam satu proses, median dan rentang dari 9 putaran, ms):

| Operasi | `3` | `3` + SIMD | `"z"` |
|---|---|---|---|
| Sign | 0,80 (0,68-1,4) | 0,72 (0,55-0,97) | 2,5 (1,9-3,4) |
| Verifikasi 1 blok | 8,1 (5,7-9,5) | 7,0 (5,2-8,6) | 18 (17-25) |
| Verifikasi bukti final | 2,0 (1,7-2,9) | 1,7 (1,3-2,4) | 6,3 (4,5-7,5) |
| Ukuran file (gzip) | 141 KB (49 KB) | 160 KB (53 KB) | 82 KB (34 KB) |

Halaman `/bench` juga dijalankan di Chromium 159 sampai selesai. Angkanya berada di kisaran yang sama.

## Node di browser

Aplikasi web utuh di Chromium 159, container yang sama, 24 Desember 2026. Node baru menyusul rantai lewat WebSocket dari server di mesin yang sama.

| Ukuran | Sebelum | Sesudah |
|---|---|---|
| Menyusul 1.500 blok, 12.000 transaksi | 19,5 detik | 6,5 detik |
| Membuka ulang setelahnya | 2,4 detik | 0,9 detik |
| CPU saat diam, seluruh browser | 2,6% satu inti | 1,6% satu inti |

- Yang diperbaiki: riwayat transaksi disusun ulang di setiap blok, tampilan diberi tahu di setiap pesan, dan state 1.000 blok ikut disimpan. Sekarang riwayat hanya disusun saat berubah, tampilan diberi tahu paling banyak 5 kali per detik, dan browser menyimpan state 100 blok.
- Sisa waktunya terutama verifikasi tanda tangan: ±0,3 ms per transaksi.
- Berkas WASM 1 MB, menjadi 272 KB setelah kompresi Brotli. `wasm-opt` hanya menghemat 0,1% setelah kompresi, jadi tidak dipakai.
- Explorer dengan statistiknya tidak menambah waktu itu: menyusul rantai yang sama butuh 5,8 detik, dan halaman validator terbuka dalam 61 ms dengan 697 blok tersimpan.
- Validator di server memakai ±8 MB memori saat diam. Puncaknya 70 MB, saat wallet dibuka.

## Jaringan utuh

`kisinode bench` di jaringan lokal dua node (validator dan satu node penerus), slot 1 detik, 24 Desember 2026. 300 alamat, 3 kali bolak-balik, 1.800 transaksi.

| Arah | Transaksi per blok | Blok | Konfirmasi (median) |
|---|---|---|---|
| Ke alamat baru | 38 | 8 | 1,2-1,9 slot |
| Balik, kiriman pertama dengan public key | 25 | 12 | 6,7 slot |
| Balik, berikutnya | 38 | 8 | 3,9 slot |

Semua blok penuh, jadi batasnya adalah ukuran blok. Dengan slot 6 detik itu berarti 6,3 TPS. Komputernya sendiri menandatangani ±2.500 dan memeriksa ±1.800 transaksi per detik.

### Empat validator

Jaringan lokal, slot 2 detik, 24 Desember 2026. 120 alamat, sekali bolak-balik, 240 transaksi. Selama itu validator 2, 3, dan 4 dibunuh bergantian (`kill -9`) dan dinyalakan lagi 3 detik kemudian.

| Arah | Transaksi per blok | Blok | Konfirmasi (median) |
|---|---|---|---|
| Ke alamat baru | 6, lalu 38 | 4 | 1 slot |
| Balik, dengan public key | 25 | 5 | 3 slot |

- Tidak ada slot yang terbuang, dan keempatnya berakhir di blok yang sama.
- Di simulasi dengan jeda 20-200 ms per pesan, satu kiriman final di semua node dalam waktu di bawah 1,5 detik kalau pengusulnya sedang mendapat giliran.

### Jaringan asli

24 Desember 2026, 4 validator di Singapura, Amerika Barat, Amsterdam, dan Eropa Barat (Northflank, 0,1 vCPU). Kiriman dikirim satu per satu dari komputer di luar jaringan itu.

| Keadaan | Kiriman | Final setelah usulan bisa dibuat | Final setelah dikirim |
|---|---|---|---|
| Keempatnya hidup | 7 | 0,3-0,6 detik | 0,5-4,0 detik |
| Northflank dimatikan | 5 | 0,4-0,8 detik | 0,8-9,7 detik |
| Northflank baru hidup lagi | 5 | 0,3-0,7 detik | 0,7-3,9 detik |

- Kolom terakhir bergantung pada saat mengirim: kiriman di paruh kedua slot menunggu slot berikutnya. Saat satu validator mati, gilirannya terlewat, jadi bisa bertambah 6 detik.
- Blok baru sampai di keempat validator dalam selisih paling lama 0,5 detik.
- Northflank kembali 13 detik setelah dinyalakan, lalu langsung mengambil 5 blok yang terlewat dan ikut memberi suara. 0,1 vCPU cukup untuk blok kecil. Blok penuh belum diukur di sana.
- Memori tiap validator ±3 MB saat sepi.
- **Pembaruan bergilir.** Keempat validator diganti ke versi baru satu per satu, sambil 89 kiriman dikirim berurutan. Semuanya final: median 0,7 detik, paling lama 6,7 detik setelah dikirim. Setiap validator mati 3-6 detik di Railway dan 24 detik di Northflank, lalu melanjutkan dari bloknya yang terakhir.

### Kontrak di jaringan asli

25 Desember 2026, setelah upgrade di slot 2498. Keempat validator diperbarui satu per satu 33-70 menit sebelumnya, dan 8 dari 8 kiriman di antaranya final.

| Yang dilakukan | Hasil |
|---|---|
| Blok pertama setelah upgrade | Blok 124, 23 menit sesudahnya, karena jaringan sepi. Kontrak langsung diterima |
| Membuat token dari situs, dengan wallet baru | Final 3,4 detik setelah ditekan, biaya ±0,003 KISI |
| Mengirim token dari situs | Final setelah 3,9 detik |
| `viem` dan `ethers` lewat `rpc.kevincode.space` | Nama, saldo, event, dan receipt terbaca. Satu permintaan ±0,5 detik |
| 6 panggilan berat berturut-turut (14 juta gas) | 6 blok di 6 slot berurutan, tidak ada giliran yang terlewat |
| 100 panggilan tanpa akhir ke RPC sekaligus | 25 dijalankan, 75 ditolak batas laju dalam 3,8 detik |

Validator Northflank (0,1 vCPU) ikut mengusulkan dan menyetujui blok 14 juta gas itu. Blok yang benar-benar penuh (30 juta) belum diuji di sana.

## Blok penuh berisi kontrak

Lama satu blok berisi 30 juta gas yang seluruhnya memanggil satu fungsi, 24 Desember 2026. Server yang sama dengan di atas, dan Chromium 159 di mesin itu.

| Fungsi | Harga Ethereum: server | Harga Ethereum: browser | Harga Kisinode: server | Harga Kisinode: browser |
|---|---|---|---|---|
| `ecrecover` | **2.078 ms** | **6.462 ms** | 103 ms | ±320 ms |
| P-256 | 1.317 ms | 6.604 ms | Tidak ada | |
| BLS12-381 | 443-881 ms | 2.025-4.914 ms | Tidak ada | |
| BN254 tambah | 678 ms | 3.424 ms | ±100 ms | ±510 ms |
| BN254 kali | 427 ms | 3.008 ms | 93 ms | ±600 ms |
| BN254 pairing | 422 ms | 2.219 ms | 98 ms | ±530 ms |
| ML-DSA-44 | | | 80 ms | |
| SHA-256 | 433 ms | 473 ms | Sama | Sama |
| BLAKE2 | 371 ms | 670 ms | Sama | Sama |
| Pangkat | 162 ms | 738 ms | Sama | Sama |

- Angka browser untuk harga Kisinode dihitung dari waktu per panggilan, bukan diukur ulang.
- Satu slot 6 detik. Dengan harga Ethereum, satu blok murah bisa membuat browser tertinggal dan validator kecil terlambat memberi suara.
- WASM bertambah dari 458 KB menjadi 907 KB (gzip) karena `revm`.

## Kesimpulan sementara

1. **`opt-level = 3` untuk semua target.** Di WASM, `"z"` 2,5-3x lebih lambat dan hanya menghemat 16 KB setelah gzip.
2. **SIMD di WASM tidak diaktifkan.** Median rasio per putaran 9-20% lebih cepat, tetapi tidak konsisten, dan sisa waktu CPU sudah sangat besar.
3. **Hambatan utama adalah bandwidth, bukan CPU.** Di HP A, satu blok penuh butuh 4,5 ms dari jatah 6.000 ms, yaitu kurang dari 0,1% waktu satu inti. HP yang 100x lebih lambat pun masih memenuhi batas.
4. **Simpan public key yang sudah diurai.** Verifikasi dengan kunci tersimpan sekitar 2x lebih cepat, sehingga validator sebaiknya menyimpan kunci validator lain di memori.

## Catatan metode

- Kode ukur yang sama (`bench/`) dipakai di native dan browser.
- Operasi cepat diukur per kelompok minimal 10 ms, karena browser membulatkan jamnya. Akibatnya p95 berlaku antar kelompok, bukan antar operasi.
- Waktu sign memang bervariasi: ML-DSA mengulang sampai hasilnya memenuhi syarat.
