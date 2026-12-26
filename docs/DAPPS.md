# Building apps for Kisinode

This is for websites that use contracts on Kisinode. How to write and deploy contracts is in [CONTRACTS.md](CONTRACTS.md). A complete app in one file is [sdk/example/index.html](../sdk/example/index.html), a lottery with [this contract](../contracts/src/Lottery.sol).

Sessions, batches and random numbers start on the public network on December 27, 2026, 08:20 UTC.

## Connecting

The library is one file without dependencies. Load it from the site, or build it from [`sdk/`](../sdk/README.md).

```ts
import { createPublicClient, createWalletClient, custom, http, parseEther } from 'viem';
import { KisinodeProvider, announce, kisinode } from 'https://kisinode.kevincode.space/sdk/0.1/kisinode.js';

const provider = new KisinodeProvider();
announce(provider); // wagmi and others find it by themselves

const reader = createPublicClient({ chain: kisinode, transport: http() });
const wallet = createWalletClient({ chain: kisinode, transport: custom(provider) });

let account;

connectButton.onclick = async () => {
	[account] = await wallet.requestAddresses();
	payButton.disabled = false;
};

payButton.onclick = async () => {
	const hash = await wallet.sendTransaction({ account, to: '0x…', value: parseEther('1') });
	await reader.waitForTransactionReceipt({ hash });
};
```

**Ask from a click.** The wallet opens in a window, and browsers block windows that nobody has asked for. One click opens one window, so connecting and paying have a button each (`payButton` starts disabled).

| Works | Does not |
|---|---|
| `eth_requestAccounts`, `eth_sendTransaction`, `personal_sign`, `eth_signTypedData_v4` | `eth_sign`, `eth_signTransaction`, `eth_sendRawTransaction` |
| `wallet_sendCalls`, `wallet_getCallsStatus`, `wallet_getCapabilities` | Deploying contracts. Use the wallet or `kisinode contract deploy` |
| Every method of the [RPC](CONTRACTS.md#reading-with-rpc) | Other networks |

## Several calls at once

All of them happen, or none. The usual case is to allow a contract to take tokens, and to use it at once:

```ts
await wallet.sendCalls({ account, calls: [
	{ to: token, abi: erc20Abi, functionName: 'approve', args: [shop, price] },
	{ to: shop, abi: shopAbi, functionName: 'buy', args: [item] }
] });
```

## Signing in

```ts
// Your server makes up a text with a number that it accepts only once
const message = `Sign in to example.com\nNumber: ${number}`;
const signature = await wallet.signMessage({ account, message });
```

On the server:

```ts
import { verifyMessage } from './kisinode.js';
if (await verifyMessage({ address, message, signature })) { /* … */ }
```

**Do not check signatures with viem or ethers.** They expect 65 bytes of ECDSA. These have 2,420 bytes, or 3,732 for an account that has never sent anything. Contracts use `0x4b02`, see [CONTRACTS.md](CONTRACTS.md#new-with-the-next-upgrade). They cannot check accounts without a transaction, because the network does not know their key yet.

Always put the name of your website and a new number into the text. Otherwise somebody else could use the signature.

## Sessions

For games and everything with many small steps. The person agrees once to limits, and the network enforces them. Afterwards your website signs by itself, and each transaction costs about a quarter.

```ts
import { Session } from './kisinode.js';

const session = await Session.open(provider, {
	duration: 3600,                 // seconds, 7 days at most
	limit: parseEther('2'),         // most KISI, fees included
	contracts: [{ address: game, functions: ['move(uint8)', 'claim()'] }]
});
const hash = await session.send([{ to: game, data }]);
await session.wait(hash);
```

- `Session.restore(provider)` finds it again after a reload, or returns `null`.
- A session has 256 keys, and every transaction uses one, also those that the person sends with the wallet meanwhile.
- It can only call the functions that you name. For tokens, add `tokens` with the most that it may move.
- The keys are in the IndexedDB of your website. **Whoever can run a script on your website can use them**, so ask for small limits, and set a content security policy.

## Random numbers

`block.prevrandao` is random, but whoever sends a transaction can look at it and undo everything if they do not like it. [`KisiRandom.sol`](../contracts/src/KisiRandom.sol) prevents that: first write down which later block decides, then use its number in another transaction.

```solidity
import {KisiRandom} from "./KisiRandom.sol";

decidedBy = KisiRandom.next();                          // nobody can change their bet from here on
uint256 number = KisiRandom.read(decidedBy, round);     // in a later transaction
```

- **There are only blocks when there are transactions.** If nobody sends anything, the deciding block does not come. The lottery lets `finish()` do nothing if it is too early, so that a second click is enough.
- Numbers are kept for 256 blocks. Afterwards, let another block decide.
- **Validators know more than others.** The one that builds the deciding block can give up its turn if it does not like the number. If it builds the block before as well, it knows the number while bets are still open. Do not use this if a validator could win something that is worth it, or for large amounts. [KIP-11](../kips/kip-11.md) will close the second gap. See [KIP-4](../kips/kip-4.md#what-it-is-good-for-and-what-not).

## Events

```ts
import { webSocket } from 'viem';
const live = createPublicClient({ chain: kisinode, transport: webSocket('wss://rpc.kevincode.space') });
live.watchContractEvent({ address: game, abi, onLogs: (logs) => show(logs) });
```

## Settings of your website

| If you have | It needs |
|---|---|
| A content security policy | `script-src 'wasm-unsafe-eval'` for sessions, and `connect-src https://rpc.kevincode.space` |
| `Cross-Origin-Opener-Policy` | `same-origin-allow-popups`, or the answer of the wallet never arrives |

A website must use `https`, except on `localhost`.

## Trying it out

```bash
kisinode wallet create mine.kisi
kisinode init testnet --wallet mine.kisi --slot-seconds 2
# The rules of the public network from the first block on
echo '[{"slot": 1, "contracts": true, "extended": true}]' > testnet/upgrades.json
kisinode run testnet --wallet mine.kisi --rpc 127.0.0.1:8545
```

Foundry and Hardhat can test contracts on a copy of the public network, with everything that exists there. Inside of the copy, they can act as any account:

```bash
forge test --fork-url https://rpc.kevincode.space
cast run 0x…                    # what happened inside of a transaction of the last 1,000 blocks
```

```ts
// hardhat.config.ts
chainDescriptors: { 5474: { name: 'Kisinode', hardforkHistory: { osaka: { blockNumber: 0 } } } },
networks: {
	kisinode: { type: 'http', chainId: 5474, url: 'https://rpc.kevincode.space' },
	fork: { type: 'edr-simulated', chainId: 5474, hardfork: 'osaka', forking: { url: 'https://rpc.kevincode.space' } }
}
```

The copy runs in their own EVM. It uses the gas prices of Ethereum, and does not know the functions `0x4b01` to `0x4b03`. Neither of them can deploy to the real network, because they sign with ECDSA. Use the wallet or `kisinode contract deploy`.

Free coins for the public network come from the [faucet](https://faucet.kevincode.space). What happened to a transaction, with all inner calls, is on [KisiScan](https://kisiscan.kevincode.space).
