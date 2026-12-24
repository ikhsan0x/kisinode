# Konsensus

Aturan tentang bagaimana validator menyepakati blok.

| Kode | Isi |
|---|---|
| `core/src/consensus.rs`, `core/src/validators.rs` | Suara, usulan, sertifikat, dan daftar validator |
| `consensus/` | Kapan memberi suara dan kapan blok final. Tanpa jam, jaringan, atau penyimpanan |
| `chain/src/round.rs` | Menghubungkan keputusan itu dengan blok dan disk |
| `net/src/engine.rs` | Menyebarkan usulan, suara, dan blok final |

## Janji

- **Aman:** selama yang curang kurang dari 1/3 validator, tidak pernah ada dua blok final di ketinggian yang sama. Ini berlaku walaupun pesan terlambat, hilang, atau jaringan terbelah.
- **Jalan terus:** selama lebih dari 2/3 validator hidup dan pesan sampai dalam satu slot (6 detik), transaksi masuk blok.
- Kalau 1/3 validator atau lebih mati, rantai **berhenti** dan lanjut sendiri setelah mereka kembali. Rantai tidak pernah bercabang.

| Validator | Suara yang dibutuhkan | Boleh mati |
|---|---|---|
| 1 | 1 | 0 |
| 3 | 3 | 0 |
| 4 | 3 | 1 |
| 7 | 5 | 2 |
| 32 | 22 | 10 |

Rumusnya `n * 2 / 3 + 1`. Bobot semua validator sama sampai staking ada (Tahap 6).

## Istilah

- **Ketinggian:** nomor blok yang sedang diputuskan, yaitu blok final terakhir ditambah satu.
- **Slot:** 6 detik menurut jam. Satu slot adalah satu ronde pemungutan suara. Satu ketinggian bisa butuh beberapa slot.
- **Polka:** lebih dari 2/3 *prevote* untuk blok yang sama di slot yang sama.
- **Sertifikat:** lebih dari 2/3 *precommit* untuk blok yang sama di slot yang sama. Blok yang punya sertifikat adalah final.

## Jalannya satu ketinggian

1. **Usul.** Slot `s` adalah giliran validator nomor `s mod n`. Kalau ia pernah melihat polka di ketinggian ini, ia **wajib** mengusulkan blok itu lagi, beserta polkanya. Kalau tidak, ia membuat blok baru. Tanpa transaksi, ia diam. Ia boleh mengusul sampai setengah slot, supaya kiriman yang datang di tengah slot tidak menunggu slot berikutnya, dan sisa waktunya cukup untuk memberi suara.
2. **Prevote.** Setiap validator memeriksa usulan dengan menjalankan semua transaksinya, lalu memberi satu prevote, kalau salah satu ini benar:
   - ia tidak terkunci, atau terkunci di blok yang sama
   - usulan membawa polka dari slot `r`, dan kuncinya tidak lebih baru dari `r`
3. **Kunci dan precommit.** Validator yang melihat polka di slot yang sedang berjalan mengunci blok itu, lalu memberi satu precommit.
4. **Final.** Precommit dari lebih dari 2/3 validator di satu slot menjadi sertifikat. Blok dicatat bersama sertifikatnya, kunci dilepas, dan ketinggian naik.

Aturan kuncinya sama dengan Tendermint ([arXiv 1807.04938](https://arxiv.org/abs/1807.04938)). Tiga hal dibuat berbeda:

- **Ronde mengikuti jam**, bukan penghitung waktu yang memanjang. Semua validator sudah sepakat soal slot, jadi mereka tidak perlu saling menunggu untuk pindah ronde.
- **Tidak ada suara kosong.** Di Tendermint suara kosong hanya mempercepat pindah ronde. Dengan tanda tangan 2,4 KB, suara kosong terlalu mahal, dan jaringan yang sepi tidak mengirim apa pun.
- **Usulan ulang membawa buktinya.** Polka dikirim bersama usulannya, jadi tidak ada yang bergantung pada suara lama yang mungkin tidak sampai. Bloknya sendiri tidak berubah: slot dan pembuatnya tetap yang pertama.

### Kenapa aman

Misalkan blok A final di slot `s`. Lebih dari 2/3 validator mengunci A di `s`. Polka untuk blok lain B di slot sesudahnya butuh lebih dari 2/3 prevote, jadi minimal satu validator jujur harus terkunci di A **dan** memberi prevote ke B. Itu hanya boleh kalau ia melihat polka untuk B di antara `s` dan slot itu, yang butuh pelanggaran yang sama lebih awal. Karena tidak ada yang bisa menjadi pertama, polka untuk B tidak pernah ada.

Bukti ini bergantung pada dua hal, dan keduanya dijaga kode:

- Validator jujur memberi paling banyak **satu prevote dan satu precommit per slot**, dan tidak pernah untuk slot yang lebih lama. Suara dan kuncinya ditulis ke disk sebelum dikirim, jadi mati mendadak tidak membuatnya lupa. Blok yang dikunci ikut disimpan. Kalau semua validator mati bersamaan, tidak ada orang lain yang punya blok itu.
- Semua slot di satu ketinggian memakai **daftar validator yang sama**. Daftar itu ditentukan dari slot blok induknya, bukan dari slot yang sedang berjalan.

## Yang ditandatangani

| Pesan | Konteks FIPS 204 | Isi |
|---|---|---|
| Usulan | `KISI-v1/block` | Hash genesis, ketinggian, slot, ID blok, slot polka |
| Prevote | `KISI-v1/prevote` | Hash genesis, ketinggian, slot, ID blok |
| Precommit | `KISI-v1/precommit` | Hash genesis, ketinggian, slot, ID blok |

- Hash genesis mencegah suara dari satu jaringan uji dipakai di jaringan lain yang memakai kunci sama.
- Blok tidak punya tanda tangan sendiri. Sertifikatnya sudah membuktikan bahwa validator menerimanya, termasuk siapa pembuatnya.

## Sertifikat

- Berisi nomor slot dan daftar pasangan (nomor validator, tanda tangan), terurut, tanpa pengulangan, dan **tepat** sebanyak suara yang dibutuhkan. Jadi ukurannya tidak bisa digelembungkan.
- Header memuat sidik jari daftar validator (`validators_root`), sehingga sertifikat blok terbaru bisa diperiksa walaupun blok di antaranya belum diunduh.
- Satu sertifikat mengesahkan semua blok di belakangnya, karena setiap header memuat ID induknya. Node hanya menyimpan sertifikat blok terbaru dan setiap ketinggian kelipatan 16, ditambah nomor penanda tangan semua blok.
- Node yang menyusul meminta sampai kelipatan 16 berikutnya. Header dan sertifikatnya datang dulu, dan diperiksa **sebelum** satu blok pun dijalankan.

| Validator | Ukuran sertifikat |
|---|---|
| 1 | 2,4 KB |
| 4 | 7,3 KB |
| 32 | 53 KB |

## Aturan yang bisa diperbarui

- Aturan awal ada di genesis. Perubahan sesudahnya ada di daftar **upgrade**, masing-masing dengan slot mulai berlaku. Daftar ini tidak ikut hash genesis, jadi menambahnya tidak membuat jaringan baru.
- `version` di header adalah 1 ditambah jumlah upgrade yang sudah berlaku di slot blok itu. Node yang melihat blok **bersertifikat** dengan versi yang tidak ia kenal tahu bahwa ia sendiri yang ketinggalan. Ia berhenti mengusul dan memberi tahu pemiliknya untuk memperbarui program (di web: muat ulang). Usulan saja tidak cukup sebagai bukti, dan node dengan aturan lain diputus tanpa diblokir.
- Upgrade jaringan publik ada di `web/static/network.json` dan ikut tertanam di program. Jaringan lain memakai `upgrades.json` di folder datanya.
- Node boleh diperbarui satu per satu sebelum slot itu, karena upgrade yang belum berlaku tidak memengaruhi apa pun.
- Lama slot tidak bisa diubah, karena semua waktu dihitung darinya.
- Penggantian daftar validator juga lewat upgrade, sampai staking ada. Daftar baru berlaku mulai blok yang **induknya** berada di slot upgrade atau sesudahnya.

Contoh isi daftarnya:

```json
[
  { "slot": 120000, "rules": { "slot_seconds": 6, "max_block_len": 100000, "...": "semua aturan ditulis lengkap" } },
  { "slot": 150000, "validators": ["01dfe6b5...", "01a2c3d4..."] }
]
```

## Cara mengujinya

- **Semua kemungkinan dicoba** (`consensus/src/exhaustive.rs`): 4 validator dengan 1 yang curang, pesan datang dalam urutan apa pun atau tidak datang, dan validator jujur mati lalu hidup dengan jam yang mundur. Totalnya jutaan keadaan berbeda, dan tidak satu pun berisi dua blok final. Pencarian ini juga dibuktikan bisa menemukan bug: mengabaikan kunci, menerima polka lama, melupakan suara saat mati, dan memberi suara untuk slot lama semuanya ketahuan. Setelah mengubah aturan, jalankan juga `cargo test -p kisi-consensus -- --ignored`.
- **Jaringan tiruan** (`chain/tests/network.rs`): blok dan tanda tangan sungguhan, koneksi yang putus acak, jaringan terbelah, semua validator mati di saat yang paling buruk, dan kunci validator yang sama dijalankan di dua mesin.
- **Program sungguhan** (`node/tests/cli.rs`, `web/tests/browsers.js`): empat proses, satu dibunuh lalu kembali.

## Yang belum ada

- **Hukuman.** Validator yang memberi dua suara berbeda di slot yang sama dicatat di log, tetapi belum dihukum (Tahap 6).
- **Penyebaran hemat untuk banyak validator.** Setiap server meneruskan suara ke semua server yang mungkin belum punya. Dengan 4 validator itu ±160 KB per blok di seluruh jaringan, tetapi dengan 32 validator menjadi terlalu boros. Sebelum staking dibuka, suara harus ditawarkan lewat ID dulu, seperti transaksi (Tahap 6).
- **Validator di browser.** IndexedDB tidak bisa menjamin suara sudah di disk sebelum dikirim.
- **Snapshot.** Node baru masih memeriksa semua blok sejak awal (Tahap 7).
