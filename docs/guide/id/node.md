# Jalankan node sendiri

Program `kisinode` menjalankan node di komputer atau server. Ia menyimpan dan memeriksa semua blok, tetapi tidak memberi suara, kecuali Anda memberinya wallet validator.

## Mendapatkan programnya

Pasang dengan [Rust](https://rustup.rs), dari salinan [kode sumbernya](https://github.com/ikhsan0x/kisinode):

```bash
cargo install --path node
```

Atau unduh program jadi dari halaman [Actions](https://github.com/ikhsan0x/kisinode/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+is%3Asuccess): buka proses terbaru di daftar itu, yang hanya berisi proses dari `main`, lalu pilih `kisinode-Windows-X64`, `kisinode-Linux-X64`, atau `kisinode-macOS-ARM64`. Jangan memakai proses dari pull request: siapa pun bisa menjalankannya dengan program buatan sendiri.

Untuk Linux ada juga [rilis jadi](https://github.com/ikhsan0x/kisinode/releases), yang bisa diunduh tanpa akun GitHub.

## Bergabung ke jaringan uji

```bash
kisinode join
```

Blok disimpan di folder `kisinode-data`. Biarkan programnya berjalan. Ia menjawab di komputer Anda sendiri di `http://127.0.0.1:5474`, misalnya `/status`.

Untuk mulai dalam hitungan detik, tanpa blok lama, pakai folder baru:

```bash
kisinode join folder-baru --snapshot
```

Node seperti ini tidak bisa memberi tahu node lain tentang blok yang lebih lama.

## Checkpoint

Node yang belum pernah terhubung tidak bisa membedakan sendiri riwayat asli dari yang palsu. Ia butuh satu blok dari pihak yang Anda percaya, yaitu **checkpoint**. Program sudah membawa satu. Kalau program Anda sudah lama, atau node mati lebih dari 5 hari, lihat blok terbaru di [KisiScan](https://kisiscan.kevincode.space/checkpoint), lalu berikan ke node:

```bash
kisinode join --checkpoint HEIGHT:ID
```

Alasannya dijelaskan di [New nodes](../../CONSENSUS.md#new-nodes) (bahasa Inggris).

## Melihat isi jaringan

[KisiScan](https://kisiscan.kevincode.space) menampilkan setiap blok, kiriman, dan kontrak di jaringan. Di terminal, `kisinode --help` menampilkan hal lain yang bisa dilakukan program ini, seperti wallet, stake, dan kontrak.
