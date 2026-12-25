# Konsensus

Aturan tentang bagaimana validator menyepakati blok.

| Kode | Isi |
|---|---|
| `core/src/consensus.rs`, `core/src/validators.rs` | Suara, usulan, sertifikat, dan daftar validator |
| `consensus/` | Kapan memberi suara dan kapan blok final. Tanpa jam, jaringan, atau penyimpanan |
| `chain/src/round.rs` | Menghubungkan keputusan itu dengan blok dan disk |
| `net/src/engine.rs` | Menyebarkan usulan, suara, dan blok final |

## Janji

- **Aman:** selama yang curang memegang kurang dari 1/3 suara, tidak pernah ada dua blok final di ketinggian yang sama. Ini berlaku walaupun pesan terlambat, hilang, atau jaringan terbelah.
- **Jalan terus:** selama pemilik lebih dari 2/3 suara hidup dan pesan sampai dalam satu slot (6 detik), transaksi masuk blok.
- Kalau pemilik 1/3 suara atau lebih mati, rantai **berhenti** dan lanjut sendiri setelah mereka kembali. Rantai tidak pernah bercabang.

Besarnya suara mengikuti stake ([STAKING.md](STAKING.md)). Validator dari genesis atau upgrade masing-masing punya satu suara. Kalau semua suara sama besar:

| Validator | Suara yang dibutuhkan | Boleh mati |
|---|---|---|
| 1 | 1 | 0 |
| 3 | 3 | 0 |
| 4 | 3 | 1 |
| 7 | 5 | 2 |
| 32 | 22 | 10 |

Kalau berbeda, yang dihitung bobotnya: satu validator dengan 40% stake yang mati sudah menghentikan rantai, dan sepuluh validator kecil dengan 20% stake tidak.

Di dokumen ini, "2/3 validator" selalu berarti 2/3 bobot suara.

## Istilah

- **Ketinggian:** nomor blok yang sedang diputuskan, yaitu blok final terakhir ditambah satu.
- **Slot:** 6 detik menurut jam. Satu slot adalah satu ronde pemungutan suara. Satu ketinggian bisa butuh beberapa slot.
- **Polka:** lebih dari 2/3 *prevote* untuk blok yang sama di slot yang sama.
- **Sertifikat:** lebih dari 2/3 *precommit* untuk blok yang sama di slot yang sama. Blok yang punya sertifikat adalah final.

## Jalannya satu ketinggian

1. **Usul.** Setiap slot adalah giliran satu validator: nomor `s mod n` untuk validator yang ditunjuk, atau menurut hash dan bobot untuk yang terpilih dengan stake. Kalau ia pernah melihat polka di ketinggian ini, ia **wajib** mengusulkan blok itu lagi, beserta polkanya. Kalau tidak, ia membuat blok baru. Tanpa transaksi, ia diam. Ia boleh mengusul sampai setengah slot, supaya kiriman yang datang di tengah slot tidak menunggu slot berikutnya, dan sisa waktunya cukup untuk memberi suara.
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
- Semua slot di satu ketinggian memakai **daftar validator yang sama**. Daftar itu ditentukan dari state sesudah blok induknya, bukan dari slot yang sedang berjalan.

## Yang ditandatangani

| Pesan | Konteks FIPS 204 | Isi |
|---|---|---|
| Usulan | `KISI-v1/block` | Hash genesis, ketinggian, slot, ID blok, slot polka |
| Prevote | `KISI-v1/prevote` | Hash genesis, ketinggian, slot, ID blok |
| Precommit | `KISI-v1/precommit` | Hash genesis, ketinggian, slot, ID blok |

- Hash genesis mencegah suara dari satu jaringan uji dipakai di jaringan lain yang memakai kunci sama.
- Blok tidak punya tanda tangan sendiri. Sertifikatnya sudah membuktikan bahwa validator menerimanya, termasuk siapa pembuatnya.

## Sertifikat

- Berisi nomor slot dan daftar pasangan (nomor validator, tanda tangan), terurut, tanpa pengulangan, dan **tidak satu pun berlebih**: tanpa salah satu tanda tangannya, bobotnya tidak lagi cukup. Jadi ukurannya tidak bisa digelembungkan.
- Header memuat sidik jari daftar validator (`validators_root`).
- Satu sertifikat mengesahkan semua blok di belakangnya, karena setiap header memuat ID induknya. Node hanya menyimpan sertifikat blok terbaru, setiap ketinggian kelipatan 16, dan **blok terakhir setiap daftar validator**, ditambah nomor penanda tangan semua blok.
- Node yang menyusul meminta sampai kelipatan 16 berikutnya, atau sampai daftar validatornya berganti. Header dan sertifikatnya datang dulu, dan diperiksa **sebelum** satu blok pun dijalankan.
- Node yang tertinggal jauh belum mengenal validator blok terbaru, karena mereka dipilih di blok yang belum ia punya. Pengakuan seperti itu hanya dipakai sebagai petunjuk untuk mulai mengunduh. Validator tidak berhenti mengusul karenanya, kecuali yang mengaku sudah pernah mengirim blok yang benar.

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
- Daftar validator juga bisa diganti lewat upgrade, sampai pemilihan pertama dengan stake. Daftar baru berlaku mulai blok yang **induknya** berada di slot upgrade atau sesudahnya.

Contoh isi daftarnya:

```json
[
  { "slot": 120000, "rules": { "slot_seconds": 6, "max_block_len": 100000, "...": "semua aturan ditulis lengkap" } },
  { "slot": 150000, "validators": ["01dfe6b5...", "01a2c3d4..."] }
]
```

## Cara mengujinya

- **Semua kemungkinan dicoba** (`consensus/src/exhaustive.rs`): 4 validator dengan 1 yang curang, bobot sama maupun tidak rata, pesan datang dalam urutan apa pun atau tidak datang, dan validator jujur mati lalu hidup dengan jam yang mundur. Totalnya jutaan keadaan berbeda, dan tidak satu pun berisi dua blok final. Pencarian ini juga dibuktikan bisa menemukan bug: mengabaikan kunci, menerima polka lama, melupakan suara saat mati, memberi suara untuk slot lama, dan menerima bobot 2/3 yang pas semuanya ketahuan. Setelah mengubah aturan, jalankan juga `cargo test -p kisi-consensus -- --ignored`.
- **Jaringan tiruan** (`chain/tests/network.rs`): blok dan tanda tangan sungguhan, koneksi yang putus acak, jaringan terbelah, semua validator mati di saat yang paling buruk, validator yang masuk dan keluar, dan kunci validator yang sama dijalankan di dua mesin.
- **Program sungguhan** (`node/tests/cli.rs`, `web/tests/browsers.js`): empat proses, satu dibunuh lalu kembali.

## Penyebaran suara

- Usulan dan suara **sendiri** dikirim langsung ke semua server yang terhubung.
- Milik **orang lain** hanya ditawarkan lewat hash-nya, sekali per 0,1 detik, dan dikirim kalau diminta. Kalau yang menawarkan tidak menjawab dalam satu detik, penawar lain yang ditanya. Dengan 7 validator yang saling terhubung, satu blok butuh 91 pengiriman suara, dan batas bawahnya 84.
- Node yang meneruskan sebuah usulan mengingat isinya sampai usulan berikutnya, juga kalau ternyata salah. Kalau tidak, pengusul curang bisa membuat validator jujur saling mengira tidak menjawab.
- Penawaran ada sejak protokol versi 4. Node versi 3 menolak nomor versi lain, jadi versi 4 dititipkan di empat byte terakhir ID node pada perkenalan.

## Yang belum ada

- **Validator di browser.** IndexedDB tidak bisa menjamin suara sudah di disk sebelum dikirim.
- **Snapshot.** Node baru masih memeriksa semua blok sejak awal (Tahap 7).
