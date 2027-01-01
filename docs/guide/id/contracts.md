# Token dan smart contract

Kontrak adalah program yang berjalan di jaringan. Kontrak ditulis dengan Solidity dan dikompilasi dengan alat yang sama seperti di Ethereum.

## Membuat token tanpa kode

1. Di HP, buka **Lainnya**, lalu pilih **Buat token**. Di komputer, pilih **Token** di menu.
2. Isi **Nama token**, **Simbol**, dan **Jumlah**.
3. Tentukan apakah jumlahnya boleh ditambah nanti. Dengan **Tidak akan pernah**, Anda sendiri pun tidak bisa mengubahnya. Dengan **Ya, sampai batas tertentu**, orang lain harus percaya bahwa Anda tidak membuat terlalu banyak.
4. Pilih **Tinjau**, lalu **Buat sekarang**.

Semua token awalnya milik Anda. Mengirimnya memakai biaya jaringan dalam KISI. **Siapa pun bisa memakai nama yang sama**, jadi berikan alamat tokennya ke orang lain. Token buatan sendiri untuk belajar dan tidak punya harga.

## Membuat token unik, misalnya sertifikat

Token unik (NFT) hanya ada satu. Token unik dikumpulkan dalam koleksi, misalnya semua sertifikat satu kelas.

1. Pilih **Token unik**, lalu **Buatan Anda** (di komputer **Koleksi buatan Anda**), lalu **Buat koleksi**. Jumlah terbanyaknya tidak bisa dinaikkan lagi, jadi lebihkan sedikit.
2. Di koleksinya, pilih **Buat token**. Dengan **Daftar**, tempel satu baris untuk tiap orang: penerimanya, lalu tautannya, langsung dari spreadsheet.
3. Daftar lebih dari 20 orang dibagi menjadi beberapa transaksi, dan Anda menandatangani satu per satu.

**Tautannya publik dan tidak bisa diubah atau dihapus.** Jangan menaruh nama siswa, nilai, atau nomor HP di situ. Untuk itu lebih baik memakai [bukti](proofs.md). Aplikasi tidak memuat gambar token unik secara otomatis, karena situsnya akan melihat alamat internet Anda.

## Memasang kontrak sendiri

Buka **Smart contract**, pilih **Pasang kontrak**, lalu berikan berkas JSON hasil Foundry, Hardhat, atau Remix. Kompilasi dengan `evmVersion` `osaka` atau yang lebih lama.

## Memakai kontrak

Pilih **Buka kontrak lain**, lalu tempel alamatnya. Rantai hanya menyimpan kode mesin, jadi Anda mungkin perlu ABI dari pembuatnya. Kalau KisiScan sudah memverifikasi kode sumbernya, aplikasi mengenal fungsi-fungsinya.

Setiap panggilan dicoba dulu di node Anda, jadi penolakan terlihat sebelum ada biaya. **Siapa pun bisa memasang kontrak, dan kodenya bisa berbahaya.** Kirim hanya ke kontrak yang Anda percaya.

## Untuk developer

Alat Ethereum seperti viem dan ethers bisa membaca rantai di `https://rpc.kevincode.space`, nomor jaringan 5474. MetaMask tidak bisa mengirim, karena tanda tangannya tidak post-quantum. Situs web memakai wallet Kisinode.

- [Smart contract dan RPC](../../CONTRACTS.md) (bahasa Inggris)
- [Membuat aplikasi yang memakai wallet](../../DAPPS.md) (bahasa Inggris)
