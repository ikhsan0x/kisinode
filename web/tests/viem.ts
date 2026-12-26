/** The part of `browsers.js` that runs on a website which only knows viem. */
import { createWalletClient, custom, hashTypedData, parseEther, type EIP1193Provider, type Hex } from 'viem';
import { KisinodeProvider, kisinode, verifyHash } from '../../sdk/src/index';

const query = new URLSearchParams(location.search);
const rpc = query.get('rpc')!;
const provider = new KisinodeProvider({ wallet: query.get('wallet')!, rpc });
const wallet = createWalletClient({
	chain: kisinode,
	transport: custom(provider as unknown as EIP1193Provider)
});

const account = async () => (await wallet.getAddresses())[0];

const steps = {
	connect: async () => (await wallet.requestAddresses())[0],
	pay: async (to: Hex) =>
		wallet.sendTransaction({ account: await account(), to, value: parseEther('0.25') }),
	async typed() {
		const permit = {
			domain: { name: 'Test', chainId: 5474, verifyingContract: `0x${'11'.repeat(20)}` as Hex },
			types: { Permit: [{ name: 'spender', type: 'address' }, { name: 'value', type: 'uint256' }] },
			primaryType: 'Permit',
			message: { spender: `0x${'22'.repeat(20)}` as Hex, value: 5n }
		} as const;
		const address = await account();
		const signature = await wallet.signTypedData({ account: address, ...permit });
		const hash = hashTypedData(permit);
		const other = hashTypedData({ ...permit, message: { ...permit.message, value: 6n } });
		const check = (hash: Hex) => verifyHash({ address, hash, signature }, rpc);
		return JSON.stringify([await check(hash), await check(other)]);
	},
	async calls(to: Hex) {
		const calls = [1, 2].map((n) => ({ to, value: parseEther(`${n}`) }));
		const { id } = await wallet.sendCalls({ account: await account(), calls, forceAtomic: true });
		const { status, receipts } = await wallet.waitForCallsStatus({ id });
		return `${status} ${receipts?.length}`;
	}
};
Object.assign(window, { steps });
