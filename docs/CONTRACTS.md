# Smart contracts on Kisinode

Contracts are written in Solidity and compiled with the usual tools for Ethereum. They run in `revm` with the rules of Osaka. Code: `core/src/evm/`, `chain/src/token.rs`, `node/src/rpc/`.

**Only sending transactions is different.** MetaMask and other tools use ECDSA signatures, which do not withstand quantum computers, so their transactions are refused. Use the page Contracts of the website, `kisinode contract`, or `kisi_sendTransaction`. For **reading**, all Ethereum tools work as they are.

## Deploying a contract

**On the website:** Home → Contract. "Create a token" makes an ERC-20 token without any code. "Deploy a contract" takes the JSON of Foundry, Hardhat or solc. Every call is tried out first on the node in that browser, so you see a refusal before it costs anything.

**In a terminal**, with a node running (`kisinode join`):

```bash
kisinode contract deploy mine.kisi out/Token.sol/Token.json "Kopi Susu" KOPI "1000000 ether"
kisinode contract call   mine.kisi kisi... "transfer(address,uint256)" kisi... "250 ether"
kisinode contract read   kisi... "balanceOf(address) returns (uint256)" kisi...
```

**Numbers are in the smallest unit.** Tokens usually have 18 decimals, so 1 token = `"1 ether"` = 1000000000000000000. Without `ether`, `1000000` means 0.000000000001 tokens. The website does this for you.

`--value 1.5` sends KISI along, and is written in KISI. Addresses can be written as `kisi...` or `0x...`, which are the same address.

Compile with the `evmVersion` `osaka` or an older one.

## Publishing the source code

[KisiScan](https://kisiscan.kevincode.space) shows the source code of a contract once somebody has sent it, and the compiler turns it into exactly the code on the chain. From then on, the wallet also shows the names of its functions. Send it with the form on the page of the contract, or with Foundry:

```bash
forge verify-contract --verifier custom --verifier-url https://kisiscan.kevincode.space/api \
  --rpc-url https://rpc.kevincode.space 0x… src/Token.sol:Token
```

Foundry's `--verifier etherscan` only accepts networks that it knows. For Hardhat, add this to `hardhat.config.ts` and run `hardhat verify etherscan`. The key can be anything:

```ts
chainDescriptors: {
  5474: {
    name: 'Kisinode',
    blockExplorers: {
      etherscan: {
        name: 'KisiScan',
        url: 'https://kisiscan.kevincode.space',
        apiUrl: 'https://kisiscan.kevincode.space/api'
      }
    }
  }
},
verify: { etherscan: { apiKey: 'none' } }
```

## Reading with RPC

Public address: `https://rpc.kevincode.space`, network number 5474. Your own node: `http://127.0.0.1:5474/rpc`, or open to everybody with `--rpc 0.0.0.0:8545`.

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

| Group | Methods |
|---|---|
| Chain | `eth_chainId`, `eth_blockNumber`, `eth_syncing`, `net_version`, `net_peerCount`, `web3_clientVersion` |
| Fees | `eth_gasPrice`, `eth_maxPriorityFeePerGas`, `eth_feeHistory`, `eth_estimateGas` |
| State | `eth_getBalance`, `eth_getTransactionCount`, `eth_getCode`, `eth_getStorageAt`, `eth_call` |
| Blocks | `eth_getBlockByNumber`, `eth_getBlockByHash`, `eth_getBlockReceipts`, `eth_getBlockTransactionCountBy…` |
| Transactions | `eth_getTransactionByHash`, `eth_getTransactionReceipt`, `eth_getTransactionByBlock…AndIndex`. Ethereum has no word for stake, so these show it as a payment of 0 KISI from an account to itself. `kisi_getBlock` tells what it was |
| Events | `eth_getLogs`, at most 10,000 blocks per request, filters, and `eth_subscribe` over WebSocket |
| Trying out | `eth_simulateV1`, `eth_createAccessList`, `debug_traceTransaction`, `debug_traceCall`, `debug_traceBlockBy…` |
| Others | `web3_sha3`, `txpool_status`, `eth_getTransactionBySenderAndNonce` |
| Kisinode | `kisi_prepareTransaction` (nonce, gas and price), `kisi_sendTransaction` (a transaction in `borsh` as hex, and `{"private": true}` if only validators may see it, see [KIP-21](../kips/kip-21.md)), `kisi_getPrivateTransaction`, `kisi_getRules` (gas limit, prices and upgrades), `kisi_getSessions`, `kisi_getRandomness`, `kisi_getAutomaticCalls`, and those for [stakes](STAKING.md#rpc) |

- Limits and reasons are in [KIP-8](../kips/kip-8.md). Websites that also want to send use [the library](DAPPS.md).
- The state is only there for the last 1,000 blocks.
- `latest`, `safe` and `finalized` mean the same, because every block is final at once.
- `r`, `s` and `v` are always zero. ML-DSA signatures do not fit into that format.
- Every visitor gets a share of the **working time** of the server: 10% all the time, and 3 seconds at once. Heavy requests use it up faster.

## Differences from Ethereum

| What | On Kisinode |
|---|---|
| Coin | `1 ether` means 1 KISI |
| Gas at the start | 21,000 + 300 per byte of the transaction, because signatures of 2,420 bytes take up room in a block. Deploying: +32,000, and 2 per 32 bytes |
| Fees | Are not burned. 30% go to the community pool, the rest to the proposer of the block |
| Limits | 16,777,216 gas per transaction, 30 million per block, 24,576 bytes of code |
| Time between blocks | 6 seconds, but **there are only blocks when there are transactions**. Use `block.timestamp` to measure time, never `block.number` |
| `blockhash(n)` | Only the previous block. Older ones are zero, because browsers do not keep them |
| `block.prevrandao` | The random number of the block, see below. Before block 286 it was the id of the previous block, which anybody could guess |
| `selfdestruct` | A contract that is made and destroyed in the same transaction and names itself as the receiver destroys its KISI for good, as on Ethereum |
| Long inputs | Every byte costs 300 gas, and a call can use 16,777,216. Above about 55 KB nothing is left for the contract, so the call fails |
| `ecrecover` | Exists, but no account of Kisinode can make such a signature |
| Built-in functions | Some have other prices, and three groups are missing. See below |

A transaction that fails inside a contract still gets into a block and pays for its gas. Status, gas and events of every transaction are part of `results_root` in the header, so the validators vouch for them too.

### What a plain transfer costs

Sending KISI always uses 782,700 gas: 21,000 for every transaction, and 300 for each of its 2,539 bytes. 2,420 of those are the signature. At the lowest price that is about 0.0008 KISI. The first transaction of an account also brings its public key and uses 1,176,600 gas.

The limit is always the same number, because a transfer runs no contract, so its gas is known before it is sent.

### Built-in functions

The prices of Ethereum were made for fast libraries in C. Here everything is plain Rust, so that browsers calculate exactly the same. With the original prices, a block full of `ecrecover` (for about 0.03 KISI) would take 2.1 seconds on a server and 6.5 seconds in a browser, longer than a slot. So the prices are different:

| Address | Function | Gas | On Ethereum |
|---|---|---|---|
| `0x01` | `ecrecover` | 60,000 | 3,000 |
| `0x02`-`0x05`, `0x09` | SHA-256, RIPEMD-160, copy, exponentiation, BLAKE2 | Same | |
| `0x06` | BN254 add | 1,000 | 150 |
| `0x07` | BN254 multiply | 30,000 | 6,000 |
| `0x08` | BN254 pairing | 200,000 + 140,000 per pair | 45,000 + 34,000 |
| `0x0a`-`0x11`, `0x100` | KZG, BLS12-381, P-256 | **Do not exist** | |
| `0x4b01` | Verify ML-DSA-44 | 35,000 | Does not exist |

Calling a function that does not exist succeeds with an empty answer, just like calling an ordinary address. An upgrade can add functions later. Removing one would break contracts, so the list is short on purpose.

### Verifying post-quantum signatures

Input of `0x4b01`: a message of 32 bytes, a signature of 2,420 bytes, then a public key of 1,312 bytes. The answer is 1 or 0. The signature must be made with the FIPS 204 context `KISI-v1/contract`, so that nobody can use the signature of a transaction again inside a contract.

```solidity
function verify(bytes calldata input) external view returns (bool) {
    (bool ok, bytes memory output) = address(0x4b01).staticcall(input);
    return ok && output.length == 32 && abi.decode(output, (bool));
}
```

## New since block 286

The public network changed at slot 35400, on December 27, 2026, 08:20 UTC. Older contracts stayed as they were.

| What | Since then |
|---|---|
| `block.prevrandao` | A random number that nobody knew in advance. Good for games, with limits: read [KIP-4](../kips/kip-4.md#what-it-is-good-for-and-what-not) before you use it |
| `0x4b03` | The random number of one of the last 256 blocks, for 2,100 gas. The input is the height as a word |
| `0x4b02` | Whether an account has signed a message, with its current key, for 37,600 gas ([KIP-5](../kips/kip-5.md)) |
| `blockhash(n)` | The last 256 blocks. The contract `0x0000F908…2935` knows 8,191 |
| CREATE2 factory, Multicall3 | At the same addresses as on other chains, so Foundry and viem find them |
| WKISI | `0x4b49534900000000000000000000000000000001`, like WETH |
| Several calls in one transaction | Up to 16, all or none, also paid by somebody else ([KIP-2](../kips/kip-2.md)) |
| Sessions | One signature, then 256 small ones. A payment needs 186,600 gas ([KIP-3](../kips/kip-3.md)) |
| Gas | New data costs ten times more, and hashing twice as much ([KIP-6](../kips/kip-6.md)). 60 million per block. A transaction may use up to that for new data, and 16,777,216 for work |

`eth_estimateGas` knows all of these prices. **Do not write gas numbers into contracts or scripts.**

## Contracts that every network has

They exist on the public network since block 498 (December 29, 2026), and on others from an upgrade `"services": true` on. From then on, blocks make two calls by themselves ([KIP-10](../kips/kip-10.md)), which `eth_getLogs` and receipts show like transactions.

| Address | Contract |
|---|---|
| `0x4b49534900000000000000000000000000000002` | MultiSend ([KIP-13](../kips/kip-13.md)) |
| `0x4b49534900000000000000000000000000000003` | Random numbers on request, `KisiVrf` ([KIP-11](../kips/kip-11.md)) |
| `0x4b49534900000000000000000000000000000004` | Scheduled calls, `KisiScheduler` ([KIP-12](../kips/kip-12.md)) |
| `0x4b49534900000000000000000000000000000005` | Names that end in `.kisi`, `KisiNames` ([KIP-14](../kips/kip-14.md)) |
| `0xba5Ed099633D3B313e4D5F7bdc1305d3c28ba5Ed` | CreateX, as on Ethereum ([KIP-13](../kips/kip-13.md)) |

### Stricter rules

[KIP-20](../kips/kip-20.md) is active since slot 122550 (January 2, 2027, 09:35 UTC, first block 860), and on other networks with an upgrade `"revised": true`. It has put new code at the addresses of `KisiVrf` and `KisiNames`. All names, requests and balances stay.

- **Names:** the two steps of a registration have to be 60 seconds apart. Before, one block was enough, so whoever built blocks could hold a registration back and take the name.
- **Random numbers on request:** what is decided is always delivered, and at most 64 requests of one contract can wait.
- **`0x4b04`:** tells which of the last 256 random numbers are new, for 2,100 gas.

How to use them, with Solidity and viem, is in [DAPPS.md](DAPPS.md#random-numbers). The addresses and ABIs for websites are in `contracts.js` of [the library](../sdk/README.md).

## Made by everybody, for everybody

Ordinary contracts on the public network since January 1, 2027, from `contracts/src/kit`. Nobody owns them, and nobody can change them. Their source code is verified on KisiScan. Other networks do not have them.

| Address | Contract | For |
|---|---|---|
| `0xEAF04Bb89476A62df19Bef77581f06C766b9ca2b` | `KisiFactory` | Tokens and collections of unique tokens, for about 40% less gas than an own copy, with `permit` for post-quantum signatures ([KIP-16](../kips/kip-16.md)) |
| `0x4AB6193cE351DbE688016d8EC5cC785C6E5A95c6` | `SharedWalletFactory` | Money that only moves if, for example, two of three people agree ([KIP-17](../kips/kip-17.md)) |
| `0x4ac0a11B21c5d78602a0a9952D6A5c24D32cDCF4` | `KisiProofs` | Certificates, attendance and documents that everybody can check ([KIP-18](../kips/kip-18.md)) |

The factories copy the code of `0x0E65Ed1C25e24D5490bE588Fd2B82523b3C50B76` (token), `0xF78F4BD51aAD873E3d4c7bdF5Fc9f1D500d48405` (collection) and `0x90d5580C870d3ccB28E098444030d06B6c9BE7dd` (shared wallet). Do not use these three directly.

## Activating contracts

Contracts are an [upgrade](CONSENSUS.md#rules-that-can-be-updated): `{"slot": 2498, "contracts": true}`. Before that slot, transactions for contracts are refused and `results_root` is zero. Plain transfers do not change at all.

## Tests

```bash
cargo test -p kisi-core --test contracts                          # also compares with plain revm
cargo test --release -p kisi-core --test contracts -- --ignored   # time of a full block, for every built-in function
cd contracts && bun install && bun run check                      # the compiled files still fit
bun test.ts ../target/release/kisinode                            # viem and ethers with a real node
```

After changing `contracts/src`, run `bun run build`. The result in `contracts/build` is committed too, because the website and the tests use it.
