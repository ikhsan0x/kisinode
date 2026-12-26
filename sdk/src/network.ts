import type { Hex } from './types';

/** Works as a chain of viem and wagmi. */
export const kisinode = {
	id: 5474,
	name: 'Kisinode',
	nativeCurrency: { name: 'Kisi', symbol: 'KISI', decimals: 18 },
	rpcUrls: {
		default: { http: ['https://rpc.kevincode.space'], webSocket: ['wss://rpc.kevincode.space'] }
	},
	blockExplorers: {
		default: {
			name: 'KisiScan',
			url: 'https://kisiscan.kevincode.space',
			apiUrl: 'https://kisiscan.kevincode.space/api'
		}
	},
	contracts: {
		multicall3: { address: '0xcA11bde05977b3631167028862bE2a173976CA11' as Hex }
	},
	testnet: true
} as const;

/** Where the wallet of the user lives. */
export const WALLET = 'https://kisinode.kevincode.space';
export const RPC = kisinode.rpcUrls.default.http[0];
