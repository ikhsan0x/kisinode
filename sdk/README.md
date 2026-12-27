# Kisinode for websites

Connects a website with the Kisinode wallet of its visitors. It has no dependencies, and works with viem, wagmi and ethers. License: MIT.

```html
<script type="module">
	import { KisinodeProvider, announce } from 'https://kisinode.kevincode.space/sdk/0.1/kisinode.js';

	const provider = new KisinodeProvider();
	announce(provider); // for the wallet lists of other libraries
	const [account] = await provider.request({ method: 'eth_requestAccounts' });
</script>
```

A second file knows the contracts that every network has. They exist only after the upgrade with services, which the public network gets on December 29, 2026, 13:20 UTC.

```js
import { addresses, namesAbi, resolveName } from 'https://kisinode.kevincode.space/sdk/0.1/contracts.js';

const found = await resolveName('budi.kisi'); // { name, address }, or undefined
```

The guide is [docs/DAPPS.md](../docs/DAPPS.md), and [example/index.html](example/index.html) is a complete small app.

| Export | |
|---|---|
| `KisinodeProvider` | The wallet as an EIP-1193 provider. Other methods go to the public node |
| `announce` | Tells other libraries about it (EIP-6963) |
| `Session` | Transactions without a question for each one, within limits |
| `verifyMessage`, `verifyHash` | Checks a signature, also on a server |
| `kisinode` | The network, in the format of viem |

From `contracts.js`, or `kisinode/contracts`:

| Export | |
|---|---|
| `addresses` | Where MultiSend, random numbers, the scheduler, names, CreateX, WKISI, Multicall3 and the CREATE2 factory are |
| `multiSendAbi`, `vrfAbi`, `schedulerAbi`, `namesAbi`, `createxAbi`, `wrappedKisiAbi` | For viem, which infers the types |
| `resolveName`, `nameOf` | A name together with its address. **A website has to show both**, and resolve again before it pays |
| `nameWord`, `readName` | Between `budi.kisi` and the word of 32 bytes of the contract |

## Building

Needs Rust and `wasm-bindgen`, like the website.

```bash
bun install && bun run build && bun run check
```

The result is also copied to `web/static/sdk/<version>/`, which is committed, because websites load it from there. **Raise the version before anything that would break them**, and never remove an old one.
