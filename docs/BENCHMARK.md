# Hasil benchmark ML-DSA-44

Tahap 0 dari [rencana](PLAN.md). **Status: belum selesai**, karena belum ada angka dari HP asli.

## Cara mengukur di HP

**Browser.** Buka halaman `/bench`, tekan Mulai, tunggu ±15 detik, lalu salin hasilnya.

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
| HP kelas bawah | Browser | | | |
| HP kelas bawah | Native | | | |
| HP kelas menengah | Browser | | | |
| HP kelas menengah | Native | | | |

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

## Kesimpulan sementara

1. **`opt-level = 3` untuk semua target.** Di WASM, `"z"` 2,5-3x lebih lambat dan hanya menghemat 16 KB setelah gzip.
2. **SIMD di WASM belum diaktifkan.** Median rasio per putaran 9-20% lebih cepat, tetapi hanya menang di 6-8 dari 9 putaran. Diputuskan setelah ada angka HP.
3. **Hambatan utama kemungkinan besar bandwidth, bukan CPU.** Satu blok penuh butuh ±8 ms dari jatah 6.000 ms. HP yang 50x lebih lambat pun masih memenuhi batas di atas.
4. **Simpan public key yang sudah diurai.** Verifikasi dengan kunci tersimpan sekitar 2x lebih cepat, sehingga validator sebaiknya menyimpan kunci validator lain di memori.

## Catatan metode

- Kode ukur yang sama (`bench/`) dipakai di native dan browser.
- Operasi cepat diukur per kelompok minimal 10 ms, karena browser membulatkan jamnya. Akibatnya p95 berlaku antar kelompok, bukan antar operasi.
- Waktu sign memang bervariasi: ML-DSA mengulang sampai hasilnya memenuhi syarat.
