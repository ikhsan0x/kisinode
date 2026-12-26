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

The guide is [docs/DAPPS.md](../docs/DAPPS.md), and [example/index.html](example/index.html) is a complete small app.

| Export | |
|---|---|
| `KisinodeProvider` | The wallet as an EIP-1193 provider. Other methods go to the public node |
| `announce` | Tells other libraries about it (EIP-6963) |
| `Session` | Transactions without a question for each one, within limits |
| `verifyMessage`, `verifyHash` | Checks a signature, also on a server |
| `kisinode` | The network, in the format of viem |

## Building

Needs Rust and `wasm-bindgen`, like the website.

```bash
bun install && bun run build && bun run check
```

The result is also copied to `web/static/sdk/<version>/`, which is committed, because websites load it from there. **Raise the version before anything that would break them**, and never remove an old one.
