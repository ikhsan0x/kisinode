# Token dan smart contract

Kontrak adalah program yang berjalan di jaringan. Kontrak ditulis dengan Solidity dan dikompilasi dengan alat yang sama seperti di Ethereum.

## Membuat token tanpa kode

1. Di aplikasi, pilih **Kontrak**, lalu **Buat token**.
2. Isi **Nama token**, **Simbol**, dan **Jumlah**.
3. Pilih **Tinjau**, lalu **Pasang sekarang**.

Semua token awalnya milik Anda. Nama dan jumlahnya tidak bisa diubah lagi. Mengirim token memakai biaya jaringan dalam KISI. Nama token bisa ditiru siapa pun, jadi cocokkan alamat kontraknya.

## Memasang kontrak sendiri

Pilih **Pasang kontrak**, lalu berikan berkas JSON hasil Foundry, Hardhat, atau Remix. Kompilasi dengan `evmVersion` `osaka` atau yang lebih lama.

## Memakai kontrak

Pilih **Buka kontrak lain**, lalu tempel alamatnya. Rantai hanya menyimpan kode mesin, jadi Anda mungkin perlu ABI dari pembuatnya. Kalau KisiScan sudah memverifikasi kode sumbernya, aplikasi mengenal fungsi-fungsinya.

Setiap panggilan dicoba dulu di node Anda, jadi penolakan terlihat sebelum ada biaya. **Siapa pun bisa memasang kontrak, dan kodenya bisa berbahaya.** Kirim hanya ke kontrak yang Anda percaya.

## Untuk developer

Alat Ethereum seperti viem dan ethers bisa membaca rantai di `https://rpc.kevincode.space`, nomor jaringan 5474. MetaMask tidak bisa mengirim, karena tanda tangannya tidak post-quantum. Situs web memakai wallet Kisinode.

- [Smart contract dan RPC](../../CONTRACTS.md) (bahasa Inggris)
- [Membuat aplikasi yang memakai wallet](../../DAPPS.md) (bahasa Inggris)
