# Smart contract di Kisinode

Kontrak ditulis dengan Solidity dan dikompilasi dengan alat Ethereum biasa. Mesinnya `revm` dengan aturan Osaka. Kode: `core/src/evm/`, `chain/src/token.rs`, `node/src/rpc/`.

**Yang berbeda hanya cara mengirim transaksi.** MetaMask dan alat lain memakai tanda tangan ECDSA, yang tidak tahan komputer kuantum, jadi transaksinya ditolak. Pakai halaman Kontrak di web, `kisinode contract`, atau `kisi_sendTransaction`. Untuk **membaca**, semua alat Ethereum bisa dipakai apa adanya.

## Memasang kontrak

**Di web:** Beranda → Kontrak. "Buat token" membuat ERC-20 tanpa menulis kode. "Pasang kontrak" menerima JSON dari Foundry, Hardhat, atau solc. Setiap panggilan dicoba dulu di node pada browser itu sendiri, jadi penolakan kontrak terlihat sebelum ada biaya.

**Di terminal**, dengan node yang sedang berjalan (`kisinode join`):

```bash
kisinode contract deploy saya.kisi out/Token.sol/Token.json "Kopi Susu" KOPI "1000000 ether"
kisinode contract call   saya.kisi kisi1... "transfer(address,uint256)" kisi1... "250 ether"
kisinode contract read   kisi1... "balanceOf(address) returns (uint256)" kisi1...
```

**Angka ditulis dalam satuan terkecil.** Token biasa punya 18 desimal, jadi 1 token = `"1 ether"` = 1000000000000000000. Tanpa `ether`, `1000000` berarti 0,000000000001 token. Halaman web menghitungnya sendiri.

`--value 1.5` ikut mengirim KISI, dan ditulis dalam KISI. Alamat boleh ditulis `kisi1...` atau `0x...`, keduanya alamat yang sama.

Kompilasi dengan `evmVersion` `osaka` atau yang lebih lama.

## Membaca lewat RPC

Alamat publik: `https://rpc.kevincode.space`, nomor jaringan 5474. Node sendiri: `http://127.0.0.1:5474/rpc`, atau terbuka untuk umum dengan `--rpc 0.0.0.0:8545`.

```ts
import { createPublicClient, defineChain, erc20Abi, http } from 'viem';

const kisinode = defineChain({
	id: 5474,
	name: 'Kisinode',
	nativeCurrency: { name: 'Kisi', symbol: 'KISI', decimals: 18 },
	rpcUrls: { default: { http: ['https://rpc.kevincode.space'] } }
});
const client = createPublicClient({ chain: kisinode, transport: http() });
await client.readContract({ address: '0x…', abi: erc20Abi, functionName: 'totalSupply' });
```

| Kelompok | Metode |
|---|---|
| Rantai | `eth_chainId`, `eth_blockNumber`, `eth_syncing`, `net_version`, `net_peerCount`, `web3_clientVersion` |
| Biaya | `eth_gasPrice`, `eth_maxPriorityFeePerGas`, `eth_feeHistory`, `eth_estimateGas` |
| State | `eth_getBalance`, `eth_getTransactionCount`, `eth_getCode`, `eth_getStorageAt`, `eth_call` |
| Blok | `eth_getBlockByNumber`, `eth_getBlockByHash`, `eth_getBlockReceipts`, `eth_getBlockTransactionCountBy…` |
| Transaksi | `eth_getTransactionByHash`, `eth_getTransactionReceipt`, `eth_getTransactionByBlock…AndIndex` |
| Event | `eth_getLogs`, paling banyak 10.000 blok per permintaan |
| Kisinode | `kisi_prepareTransaction` (nonce, gas, dan harga), `kisi_sendTransaction` (transaksi `borsh` dalam hex) |

- State hanya ada untuk 1.000 blok terakhir.
- `latest`, `safe`, dan `finalized` sama artinya, karena setiap blok langsung final.
- `r`, `s`, dan `v` selalu nol. Tanda tangan ML-DSA tidak muat di format itu.
- Setiap pengunjung mendapat jatah **waktu kerja** server: 10% terus-menerus, dan 3 detik sekaligus. Permintaan yang berat menghabiskannya lebih cepat.

## Perbedaan dari Ethereum

| Hal | Di Kisinode |
|---|---|
| Koin | `1 ether` berarti 1 KISI |
| Gas awal | 21.000 + 300 per byte transaksi, karena tanda tangan 2.420 byte memakan tempat di blok. Pasang kontrak: +32.000 dan 2 per 32 byte |
| Biaya | Tidak dibakar. 30% ke kas komunitas, sisanya ke pengusul blok |
| Batas | 16.777.216 gas per transaksi, 30 juta per blok, kode 24.576 byte |
| Waktu blok | 6 detik, tetapi **hanya ada blok kalau ada transaksi** |
| `blockhash(n)` | Hanya blok sebelumnya. Yang lebih lama bernilai nol, karena browser tidak menyimpannya |
| `block.prevrandao` | ID blok sebelumnya, jadi **bisa ditebak siapa pun**. Jangan dipakai untuk undian |
| `ecrecover` | Ada, tetapi tidak ada akun Kisinode yang bisa membuat tanda tangannya |
| Fungsi bawaan | Sebagian harganya berbeda, dan tiga kelompok belum ada. Lihat di bawah |

Transaksi yang gagal di dalam kontrak tetap masuk blok dan membayar gas. Status, gas, dan event setiap transaksi masuk ke `results_root` di header, sehingga ikut disahkan validator.

### Fungsi bawaan

Harga gas di Ethereum dihitung untuk library C yang cepat. Di sini semuanya Rust murni, supaya browser menghitung hasil yang persis sama. Dengan harga aslinya, satu blok penuh `ecrecover` (seharga ±0,03 KISI) butuh 2,1 detik di server dan 6,5 detik di browser, lebih lama dari satu slot. Karena itu harganya disesuaikan:

| Alamat | Fungsi | Gas | Di Ethereum |
|---|---|---|---|
| `0x01` | `ecrecover` | 60.000 | 3.000 |
| `0x02`-`0x05`, `0x09` | SHA-256, RIPEMD-160, salin, pangkat, BLAKE2 | Sama | |
| `0x06` | BN254 tambah | 1.000 | 150 |
| `0x07` | BN254 kali | 30.000 | 6.000 |
| `0x08` | BN254 pairing | 200.000 + 140.000 per pasang | 45.000 + 34.000 |
| `0x0a`-`0x11`, `0x100` | KZG, BLS12-381, P-256 | **Tidak ada** | |
| `0x4b01` | Periksa ML-DSA-44 | 35.000 | Tidak ada |

Memanggil fungsi yang tidak ada akan berhasil dengan jawaban kosong, sama seperti memanggil alamat biasa. Menambahkannya nanti cukup dengan upgrade; mencabutnya akan merusak kontrak, jadi daftarnya sengaja dimulai pendek.

### Memeriksa tanda tangan post-quantum

Isian `0x4b01`: pesan 32 byte, tanda tangan 2.420 byte, lalu kunci publik 1.312 byte. Jawabannya 1 atau 0. Tanda tangannya harus dibuat dengan context FIPS 204 `KISI-v1/contract`, supaya tanda tangan transaksi tidak bisa dipakai ulang di dalam kontrak.

```solidity
function verify(bytes calldata input) external view returns (bool) {
    (bool ok, bytes memory output) = address(0x4b01).staticcall(input);
    return ok && output.length == 32 && abi.decode(output, (bool));
}
```

## Mengaktifkan

Kontrak adalah [upgrade](CONSENSUS.md#aturan-yang-bisa-diperbarui): `{"slot": 2498, "contracts": true}`. Sebelum slot itu, transaksi kontrak ditolak dan `results_root` bernilai nol. Transfer biasa tidak berubah sama sekali.

Setelah aktif, database node lama tidak bisa dipakai versi program sebelum Tahap 5. Sebelum aktif, masih bisa.

## Test

```bash
cargo test -p kisi-core --test contracts                          # dibandingkan juga dengan revm polos
cargo test --release -p kisi-core --test contracts -- --ignored   # lama satu blok penuh, untuk setiap fungsi bawaan
cd contracts && bun install && bun run check                      # hasil kompilasi masih cocok
bun test.ts ../target/release/kisinode                            # viem dan ethers ke node sungguhan
```

Setelah mengubah `contracts/src`, jalankan `bun run build`. Hasilnya di `contracts/build` ikut di-commit, karena dipakai situs dan test.
