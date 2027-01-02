# Building apps for Kisinode

This is for websites that use contracts on Kisinode. How to write and deploy contracts is in [CONTRACTS.md](CONTRACTS.md). A complete app in one file is [sdk/example/index.html](../sdk/example/index.html), a lottery with [this contract](../contracts/src/VrfLottery.sol), or with [this one](../contracts/src/Lottery.sol) on a network without random numbers on request.

Sessions, batches and the random number of each block exist on the public network since block 286 (December 27, 2026).

The contracts of the network exist since block 498 (December 29, 2026): random numbers on request, scheduled calls, MultiSend, names and CreateX. A network of your own only has them after the same upgrade. Before that their addresses hold no code, and KISI that is sent there is lost. So look before you use one:

```ts
import { addresses } from 'https://kisinode.kevincode.space/sdk/0.1/contracts.js';

const ready = Boolean(await reader.getCode({ address: addresses.vrf }));
```

`contracts.js` holds their addresses and ABIs, and reads names. It is a second file, so that whoever only needs the wallet does not load it.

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

## Private transactions

While a transaction waits, everybody can see it, and somebody could send one that comes first. With `private: true`, only the server and the validators see it before it is in a block. The user sees this choice, and can change it.

```js
await provider.request({
	method: 'eth_sendTransaction',
	params: [{ from, to: '0x…', data: '0x…', private: true }]
});
```

- viem and ethers drop fields that they do not know, so use `request` of the provider.
- If no block takes it within 5 minutes, it is dropped. So wait for the receipt, and give up after 6 minutes.
- If the server cannot keep it private, the request fails and nothing is sent.
- Sessions always send in public.
- It protects from other users, and not from the validators. An exchange still needs a limit for the price. See [KIP-21](../kips/kip-21.md).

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

**Do not check signatures with viem or ethers.** They expect 65 bytes of ECDSA. These have 2,420 bytes, or 3,732 for an account that has never sent anything. Contracts use `0x4b02`, see [CONTRACTS.md](CONTRACTS.md#new-since-block-286). They cannot check accounts without a transaction, because the network does not know their key yet.

Always put the name of your website and a new number into the text. Otherwise somebody else could use the signature.

## Typed data

The wallet shows the primary type, the domain and the message of `eth_signTypedData_v4`, and refuses what it could not show truly: a field of the domain or the message that its type does not name, or a named one that is missing.

## Sessions

For games and everything with many small steps. The person agrees once to limits, and the network enforces them. Afterwards your website signs by itself, and each transaction costs about a quarter.

```ts
import { Session } from './kisinode.js';

const session = await Session.open(provider, {
	duration: 3600,                 // seconds, 7 days at most
	limit: parseEther('2'),         // most KISI, fees included
	maxFee: parseEther('0.01'),     // most for one transaction, or 0.1 without this
	contracts: [{ address: game, functions: ['move(uint8)', 'claim()'] }]
});
const hash = await session.send([{ to: game, data }]);
await session.wait(hash);
```

- `Session.restore(provider)` finds it again after a reload, or returns `null`.
- A session has 256 keys, and every transaction uses one, also those that the person sends with the wallet meanwhile.
- It can only call the functions that you name. For tokens, add `tokens` with the most that it may move. It only counts `transfer`, `transferFrom`, `approve` and `increaseAllowance`, and the wallet warns about every other function that you name beside a limit. The limit counts amounts, so for NFTs it means nothing.
- Name each contract once. The wallet refuses a request that names one twice.
- The keys are in the IndexedDB of your website. **Whoever can run a script on your website can use them**, so ask for small limits, and set a content security policy.

## Random numbers

| | Use it | |
|---|---|---|
| [`KisiVrfConsumer`](../contracts/src/KisiVrfConsumer.sol) | If a validator could gain from the number: prizes, rare items | The number comes by itself, at least two validators have to show a secret first, and each request is paid for |
| [`KisiRandom`](../contracts/src/KisiRandom.sol) | For games in which validators are not the opponents | Costs only gas, but somebody has to send a second transaction |

A complete game with a bank, limits and tests is [KisiBox](BOX.md).

`block.prevrandao` is neither: whoever sends a transaction can look at it, and undo everything if they do not like it.

### On request

The contract asks, and a few blocks later the network calls it with the number ([KIP-11](../kips/kip-11.md)). Nobody sends a second transaction.

```solidity
// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

import {KisiVrfConsumer} from "./KisiVrfConsumer.sol";

contract Dice is KisiVrfConsumer {
    uint32 private constant CALLBACK_GAS = 350_000;
    mapping(uint256 id => address player) private _players;
    mapping(address player => uint256 face) public faces;

    function roll() external payable {
        uint256 price = VRF.requestPrice(1, CALLBACK_GAS);
        // Else the money of the contract would pay
        require(msg.value >= price, "send more");
        // 1 number, decided by 2 validators
        uint256 id = VRF.requestRandomWords{value: price}(1, CALLBACK_GAS, 2);
        _players[id] = msg.sender;
        // The price of a request without an answer goes to whoever rolls next
        if (VRF.refunds(address(this)) > 0) VRF.claim(msg.sender);
        if (msg.value > price) {
            (bool sent, ) = msg.sender.call{value: msg.value - price}("");
            require(sent);
        }
    }

    function fulfillRandomWords(uint256 id, uint256[] calldata words) internal override {
        faces[_players[id]] = words[0] % 6 + 1;
    }
}
```

```ts
import { addresses, vrfAbi } from './contracts.js';

const price = await reader.readContract({
	address: addresses.vrf, abi: vrfAbi, functionName: 'requestPrice', args: [1, 350_000]
});
// The base fee can rise by an eighth with every block until yours. The rest comes back
await wallet.writeContract({ account, address: dice, abi: diceAbi, functionName: 'roll', value: price + price / 4n });
reader.watchContractEvent({ address: addresses.vrf, abi: vrfAbi, eventName: 'Fulfilled', onLogs: show });
```

- **Close all bets before you ask.** After the request, nobody may change what the number decides.
- **A callback that fails or runs out of gas is not made again.** A new slot of storage costs about 230,000 gas here, ten times more than on Ethereum, and Foundry or Hardhat do not know that. Measure on a node of Kisinode, in the state in which the callback does the most:

```ts
// Called as the network calls it. The same data sent to an address without code costs
// what every transaction costs, which the callback does not have to pay
const data = encodeFunctionData({ abi: diceAbi, functionName: 'rawFulfillRandomWords', args: [0n, [5n]] });
// A sender with code cannot send transactions, so leave its code away for this question
const stateOverride = [{ address: addresses.vrf, code: '0x' }];
const gas = (to) => reader.estimateGas({ account: addresses.vrf, to, data, stateOverride });
const needed = (await gas(dice)) - (await gas('0x000000000000000000000000000000000000dEaD'));
```

- You pay for the whole limit, `(limit + 800,000 + 1,000 per number) × base fee`, so do not set it far higher than needed.
- If no block has decided after 255 blocks, the request ends, and the price waits for whoever has asked, at `VRF.claim`. From the upgrade with [KIP-20](../kips/kip-20.md) on, this is the only way to end without an answer: what is decided is delivered, even if the queue is long.
- From that upgrade on, at most 64 requests of one contract can wait at the same time. One more fails with `TooManyRequests()`. `VRF.waitingOf(address(this))` tells how many there are.
- **What a validator can still do:** the one that shows the last secret sees the result first. It can leave its turn to the next one, and lose the fees of its block. So it can sometimes choose between two results, but never pick one. Do not use it where that is worth more than the fees.

### With the number of a later block

[`KisiRandom.sol`](../contracts/src/KisiRandom.sol) costs nothing extra: first write down which later block decides, then use its number in another transaction.

```solidity
import {KisiRandom} from "./KisiRandom.sol";

decidedBy = KisiRandom.next();                          // nobody can change their bet from here on
uint256 number = KisiRandom.read(decidedBy, round);     // in a later transaction
```

- **There are only blocks when there are transactions.** If nobody sends anything, the deciding block does not come. The [first lottery](../contracts/src/Lottery.sol) lets `finish()` do nothing if it is too early, so that a second click is enough.
- Numbers are kept for 256 blocks. Afterwards, let another block decide.
- From the upgrade with [KIP-20](../kips/kip-20.md) on, `KisiRandom.isNew(height)` tells whether the builder of a block has shown a secret. The number of any other block follows from the one before, so let a later block decide.
- **Validators know more than others.** The one that builds the deciding block can give up its turn if it does not like the number. If it builds the block before as well, it knows the number while bets are still open. Do not use this if a validator could win something that is worth it. See [KIP-4](../kips/kip-4.md#what-it-is-good-for-and-what-not).

## Scheduled calls

The network calls a contract later, once or again and again, without any server ([KIP-12](../kips/kip-12.md)). **Whoever schedules pays**, with a deposit, not whoever is called.

**Everybody can schedule a call to everything**, so the sender being the scheduler says nothing. Ask `currentJob()` whose job it is. [`Subscription.sol`](../contracts/src/Subscription.sol) takes the payer from it:

```solidity
if (msg.sender != address(SCHEDULER)) revert OnlyScheduler();
(, address payer) = SCHEDULER.currentJob();
IERC20(token).safeTransferFrom(payer, receiver, amount);
```

A contract that schedules its own call, such as an auction that ends by itself, requires `owner == address(this)` instead.

It holds nothing and belongs to nobody, so one deployment serves everybody. To pay a shop 5 tokens every 30 days, a year long:

```ts
import { addresses, schedulerAbi } from './contracts.js';

const amount = parseEther('5');
const gasLimit = 500_000;
const data = encodeFunctionData({ abi: subscriptionAbi, functionName: 'pay', args: [shop, token, amount] });
const { baseFeePerGas } = await reader.getBlock();
// The most that one call can cost (KIP-12), twice, because the base fee can rise
const fee = 2n * (BigInt(gasLimit) * 64n / 63n + 2_000_000n + 400n * BigInt(size(data))) * baseFeePerGas;
const start = BigInt(Math.floor(Date.now() / 1000) + 60);

await wallet.sendCalls({ account, calls: [
	{ to: token, abi: erc20Abi, functionName: 'approve', args: [subscription, 12n * amount] },
	{
		to: addresses.scheduler, abi: schedulerAbi, functionName: 'schedule', value: 12n * fee,
		// target, data, KISI per call, gas, first time, seconds between, how often
		args: [subscription, data, 0n, gasLimit, start, 30 * 24 * 3600, 12]
	}
] });
```

For KISI, use `zeroAddress` as `token`, pass `amount` as the KISI per call, add `12n * amount` to the deposit, and leave out `approve`.

- **Stopping:** `cancel(id)`, then `claim(account)` sends back what is left of the deposit. The numbers of your jobs are in `jobsOf(account, 0n, 100n)`.
- **A deposit that does not cover the next call** pauses the job (`Paused`). `topUp(id)` by the owner lets it go on. Missed calls are not made up for.
- **A call that fails is paid for**, and after 3 failures in a row the job is paused. A receiver sees what arrived in the `Paid` events, and has to check token and amount.

## Payments to many

One signature pays hundreds of addresses, or nobody at all ([KIP-13](../kips/kip-13.md)).

```ts
import { addresses, multiSendAbi } from './contracts.js';

await wallet.writeContract({
	account, address: addresses.multiSend, abi: multiSendAbi, functionName: 'disperseEther',
	args: [[ani, budi], [parseEther('1'), parseEther('2')]], value: parseEther('3')
});

// Tokens need to be allowed first, which fits into the same signature
await wallet.sendCalls({ account, calls: [
	{ to: token, abi: erc20Abi, functionName: 'approve', args: [addresses.multiSend, 30n] },
	{ to: addresses.multiSend, abi: multiSendAbi, functionName: 'disperseToken', args: [token, [ani, budi], [10n, 20n]] }
] });
```

From a contract. It has no `receive`, so a wrong sum fails instead of staying in it:

```solidity
// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

interface IMultiSend {
    function disperseEther(address[] calldata recipients, uint256[] calldata values) external payable;
}

contract Payroll {
    function pay(address[] calldata staff, uint256[] calldata wages) external payable {
        IMultiSend(0x4B49534900000000000000000000000000000002).disperseEther{value: msg.value}(staff, wages);
    }
}
```

## Names

`budi.kisi` leads to an address ([KIP-14](../kips/kip-14.md)). **Always show both**, because `0` and `o` look alike, and **look a name up again just before you pay**, because it can be moved or run out.

```ts
import { nameOf, resolveName } from './contracts.js';

const found = await resolveName('budi.kisi');          // { name, address }, or undefined
show(`${found.name} (${found.address})`);
// Just before paying
if ((await resolveName(found.name))?.address !== found.address) throw new Error('the name has moved');

const player = await nameOf(address);                  // only if the address has picked a name
```

In a contract, a name is a word without `.kisi`. Let the caller say which address they have seen:

```solidity
// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

interface IKisiNames {
    function resolve(bytes32 name) external view returns (address);
}

contract Tip {
    IKisiNames private constant NAMES = IKisiNames(0x4B49534900000000000000000000000000000005);

    function tip(bytes32 name, address seen) external payable {
        require(seen != address(0) && NAMES.resolve(name) == seen, "the name has moved");
        (bool sent, ) = seen.call{value: msg.value}("");
        require(sent);
    }
}
```

Registering takes two transactions in two blocks, so that nobody can take the name while yours waits. From the upgrade with [KIP-20](../kips/kip-20.md) on, the second one only works 60 seconds after the block of the first. Without a session, that is two clicks:

```ts
import { addresses, namesAbi, nameWord } from './contracts.js';

const names = { address: addresses.names, abi: namesAbi };
const word = nameWord('budi');
const secret = toHex(crypto.getRandomValues(new Uint8Array(32)));   // keep it until the second step
const commitment = await reader.readContract({ ...names, functionName: 'commitmentOf', args: [word, account, secret] });
const hash = await wallet.writeContract({ ...names, account, functionName: 'commit', args: [commitment] });
const { blockNumber } = await reader.waitForTransactionReceipt({ hash });
const { timestamp } = await reader.getBlock({ blockNumber });
// One slot more, because the time of a block is when its slot starts
await new Promise((done) => setTimeout(done, (Number(timestamp) + 66) * 1_000 - Date.now()));

const value = await reader.readContract({ ...names, functionName: 'price', args: [word, 1] });
await wallet.writeContract({ ...names, account, functionName: 'register', args: [word, account, 1, secret], value });
```

`setPrimary(word)` makes it the name that others see for you.

## The same address on every chain (CREATE3)

With [CreateX](https://github.com/pcaversaccio/createx), the address of a contract depends on who deploys and on a salt, not on the code. A website can deploy this way, because it is an ordinary call.

```solidity
// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

contract Box {
    uint256 public size;

    constructor(uint256 size_) {
        size = size_;
    }
}
```

```ts
import { addresses, createxAbi } from './contracts.js';

// Your address, then 00, then 11 bytes of your choice: nobody else gets your addresses with it
const salt = concatHex([account, '0x00', toHex('my box', { size: 11 })]);
const deploy = {
	address: addresses.createx, abi: createxAbi, functionName: 'deployCreate3',
	args: [salt, encodeDeployData({ abi: boxAbi, bytecode, args: [7n] })]
};
const { result: box } = await reader.simulateContract({ account, ...deploy });   // the address, before
await wallet.writeContract({ account, ...deploy });
```

**In the constructor, `msg.sender` is a helper of CreateX, not you.** A token that mints to `msg.sender` would be lost. Pass the owner as an argument. Hardhat Ignition and Foundry scripts cannot send such a transaction here, because they sign with ECDSA.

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
echo '[{"slot": 1, "contracts": true, "extended": true, "services": true}]' > testnet/upgrades.json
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

The copy runs in their own EVM. It uses the gas prices of Ethereum, does not know the functions `0x4b01` to `0x4b04`, and makes none of the calls that blocks make by themselves. Neither of them can deploy to the real network, because they sign with ECDSA. Use the wallet or `kisinode contract deploy`.

Free coins for the public network come from the [faucet](https://faucet.kevincode.space). What happened to a transaction, with all inner calls, is on [KisiScan](https://kisiscan.kevincode.space).
