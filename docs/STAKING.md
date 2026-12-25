# Staking

Aturan tentang siapa yang menjadi validator, dari mana reward datang, dan kapan stake hilang.

| Kode | Isi |
|---|---|
| `core/src/staking/` | Semua aturan uang: titipan, pemilihan, reward, denda, jadwal emisi |
| `core/src/validators.rs` | Bobot suara dan giliran mengusul |
| `chain/src/duties.rs` | Absen dan laporan otomatis dari node validator |
| `chain/src/stakes.rs` | Angka untuk halaman web, RPC, dan CLI |

## Ringkasnya

- Suara dan giliran mengusul mengikuti **stake**. Stake berasal dari pemilik validator dan dari siapa pun yang **menitipkan** KISI kepadanya.
- Waktu dibagi menjadi **masa** satu jam. Blok pertama setiap masa membagikan reward masa sebelumnya dan memilih validator untuk blok-blok sesudahnya.
- Validator yang curang kehilangan 5% stake, termasuk titipan orang, dan tidak bisa menjadi validator lagi. Yang mati tidak didenda, tetapi tidak mendapat reward.

## Angka

| Hal | Nilai | Tempat |
|---|---|---|
| Masa | 600 slot (1 jam) | upgrade |
| Validator aktif | Paling banyak 16, dari stake terbesar | upgrade |
| Stake minimum validator | 1.000 KISI, titipan ikut dihitung | upgrade |
| Pemilihan pertama | 4 validator yang absen, total 100.000 KISI | upgrade |
| Penarikan | Menunggu 168 masa (7 hari) | upgrade |
| Isi ulang faucet | Sampai 5.000 KISI setiap masa, dari kas | upgrade |
| Biaya pendaftaran | 10 KISI, masuk kas | kode |
| Titipan terkecil | 1 KISI | kode |
| Komisi | 0-50%, tetap sejak mendaftar | kode |
| Per akun | 16 validator dan 16 penarikan yang menunggu | kode |
| Calon validator | 128. Kalau penuh, stake terkecil memberi tempat | kode |
| Pembagian reward | 70% validator dan penitip, 30% kas komunitas | kode |
| Denda | 5%. 10% darinya untuk pelapor, sisanya ke kas | kode |

"Upgrade" berarti angkanya ada di `staking` pada `web/static/network.json`, dan bisa berbeda di jaringan lain.

## Titipan

- Semua stake satu validator ada di satu **pot**. Setiap pemilik memegang sejumlah bagian. Reward menaikkan nilai semua bagian dan denda menurunkannya, jadi keduanya tidak perlu menyentuh satu per satu pemilik.
- Reward langsung menambah titipan. Komisi masuk ke saldo validator.
- KISI yang ditarik pindah ke pot lain (satu per validator per masa) dan masih bisa didenda sampai masa tunggunya selesai. Tanpa itu, orang bisa curang lalu pergi.
- Kalau sisa titipan kurang dari 1 KISI, semuanya ikut ditarik.

## Pergantian validator

Di blok pertama setiap masa, sebelum transaksinya dijalankan:

1. **Reward** dibagikan menurut bobot di masa yang baru selesai. Bagian validator yang tidak absen masuk kas.
2. **Pemilihan.** Calon yang sudah absen dan stake-nya cukup diurutkan menurut stake, lalu diambil 16 teratas. Bobot suaranya adalah stake dalam KISI utuh.
3. **Faucet** diisi dari kas.

Blok itu sendiri masih diputuskan validator lama. Yang baru mulai di blok berikutnya, jadi satu ketinggian selalu memakai satu daftar.

Daftar lama **tetap dipakai** kalau salah satu ini terjadi:

- Pemilik 1/3 bobot atau lebih belum absen. Kalau tidak, seseorang yang bisa menahan absen orang lain bisa mengambil alih rantai. Validator yang sudah menarik stake-nya atau dikeluarkan dianggap setuju pergi.
- Total stake daftar baru di bawah batas pemilihan pertama.
- Orangnya sama dan porsi suara setiap orang berubah kurang dari 0,1%. Setiap pergantian membuat node yang menyusul harus meminta satu kali lagi.

**Giliran mengusul** adalah hash dari benih dan nomor slot, dibagi menurut bobot. Benihnya hash dari ID blok terakhir masa sebelumnya. Pengusul blok itu bisa sedikit memengaruhi urutannya dengan memilih isi blok. Itu tidak memberinya suara tambahan.

### Peralihan dari validator yang ditunjuk

Di jaringan uji publik, stake bisa dititipkan sejak slot 4800 (25 Desember 2026, 12.20 WIB).

Sejak slot upgrade, stake boleh dikunci dan validator boleh mendaftar, tetapi validator dari genesis masih memutuskan. Mereka terdaftar otomatis dengan komisi 0%. Pemilihan pertama terjadi di awal masa pertama saat syaratnya terpenuhi, tanpa siapa pun memulai ulang programnya. Reward dihitung sejak saat itu.

## Absen

Validator mengirim satu transaksi absen di setiap masa, mulai pertengahan masa. Transaksi itu gratis, karena saldo validator boleh nol, dan hanya bisa sekali per masa.

Kenapa tidak dicatat saja siapa yang memberi suara? Sertifikat bukan bagian dari blok. Memasukkannya menambah sampai 53 KB per blok, sedangkan daftar nama tanpa tanda tangan bisa dikarang pengusul.

Absen juga membuat rantai yang sepi tetap punya beberapa blok per jam.

## Hukuman

Hanya satu hal yang dihukum: **dua suara berbeda** dari kunci yang sama, untuk jenis, ketinggian, dan slot yang sama. Buktinya dua tanda tangan, jadi tidak bisa dipalsukan. Node validator melaporkannya sendiri, gratis.

- 5% dari stake dan dari semua yang sedang ditarik hilang. Validator itu dikeluarkan selamanya. Penitip bisa menarik sisanya.
- Bukti berlaku 7 hari, sama dengan masa tunggu penarikan.
- Usulan blok yang salah tidak dihukum, hanya ditolak.

Program yang jujur tidak pernah memberi dua suara, juga setelah mati mendadak. Bahayanya hanya satu: **wallet yang sama menyala di dua mesin**. Karena itu:

- Node dengan folder data kosong mendengarkan dulu selama satu setengah masa sebelum memberi suara, kalau validatornya sudah terpilih.
- Node yang melihat suara dari kuncinya sendiri yang tidak ia buat langsung berhenti memberi suara.

Keduanya membantu, tetapi bukan jaminan. Matikan mesin lama sebelum menyalakan yang baru.

## Emisi

- Tahun pertama 101.500.000 KISI, lalu turun 10% setiap tahun selama 40 tahun. Satu tahun adalah 365 hari menurut slot, jadi jaringan yang berhenti tidak memperpanjang jadwalnya.
- Tahun ke-40 membayar semua yang tersisa. Saldo genesis ditambah seluruh emisi tepat 1.000.000.000 KISI.
- Emisi kumulatif selalu dihitung dari awal (`emitted_after`), jadi pembulatan tidak pernah menumpuk. Sisa pembulatan masuk kas.
- Reward besar di awal: ±278.000 KISI per hari, sedangkan genesis hanya 1.000.000 KISI. Karena itu halaman web menulis KISI per hari, bukan persen per tahun.

## Menjadi validator

Butuh PC atau server yang menyala terus, dan 1.000 KISI (milik sendiri atau titipan).

```bash
kisinode wallet create validator.kisi          # simpan 24 katanya
kisinode join data --wallet validator.kisi     # biarkan berjalan
# di terminal lain, setelah wallet itu terisi:
kisinode stake daftar validator.kisi 1000 --komisi 5
kisinode stake lihat
```

Validator masuk daftar di masa sesudah absen pertamanya, jadi paling lama sekitar dua jam. Kalau PC dimatikan, ia keluar dari daftar di masa berikutnya dan kembali sendiri setelah dinyalakan.

Perintah lain: `kisinode stake titip`, `tarik`, dan `ambil`. Tanpa alamat, `titip` membagi rata ke semua validator aktif.

## RPC

| Metode | Isi |
|---|---|
| `kisi_getValidators` | Semua calon validator, masa berikutnya, reward per hari |
| `kisi_getStaker(alamat)` | Titipan dan penarikan satu akun |
| `kisi_prepareTransaction({from, action})` | Biaya dan nonce. `action` adalah aksi dalam encoding Borsh, hex |

Kontrak belum bisa menitipkan stake.

## Cara mengujinya

- `core/tests/staking.rs` menghitung ulang **semua uang setelah setiap blok**: saldo, stake, dan yang sedang ditarik harus tepat sama dengan genesis ditambah emisi. Termasuk simulasi 40 tahun dan ratusan blok berisi aksi acak.
- `chain/tests/network.rs` menjalankan jaringan dengan validator yang masuk, keluar, mati, dan curang.
- `node/tests/cli.rs` dan `web/tests/browsers.js` memakai program sungguhan dari mendaftar sampai mengambil stake.

## Yang belum ada

- **Pengeluaran kas** selain faucet, dan pemungutan suara untuk itu.
- **Mengubah komisi**, dan memindahkan titipan langsung ke validator lain tanpa menunggu.
- **Deposit akun** dan **hadiah untuk node tanpa stake.** Belum ada cara yang mencegah node palsu.
- **Serangan jarak jauh.** Validator yang sudah menarik stake-nya lebih dari 7 hari lalu bisa menandatangani riwayat palsu untuk node yang belum pernah terhubung. Checkpoint di Tahap 7 menutupnya.
- **Pemulihan** kalau 1/3 bobot atau lebih hilang selamanya. Rantai berhenti, dan butuh versi program baru.
