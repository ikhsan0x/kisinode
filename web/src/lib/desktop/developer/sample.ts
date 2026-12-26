import { LIBRARY } from '#lib/source.ts';

/** A website that uses the wallet. Tried out with a real browser, see docs/DAPPS.md. */
export const sample = (to: string) => `<button id="connect">Connect</button>
<button id="pay">Pay 1 KISI</button>
<script type="module">
	import { KisinodeProvider } from
		'${LIBRARY}';

	const wallet = new KisinodeProvider();
	const ask = (method, ...params) =>
		wallet.request({ method, params });

	// Each window of the wallet needs its own click
	connect.onclick = () => ask('eth_requestAccounts');
	pay.onclick = async () => {
		const [from] = await ask('eth_accounts');
		pay.textContent = await ask('eth_sendTransaction', {
			from,
			to: '${to}',
			value: '0xde0b6b3a7640000'
		});
	};
</script>
`;
