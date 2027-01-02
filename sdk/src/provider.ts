/** The wallet of the user as an EIP-1193 provider, which viem, wagmi and ethers can use. */
import { plainCalls, quantity } from './encode';
import { RPC, WALLET, kisinode } from './network';
import { askWallet } from './popup';
import { client, type Ask } from './rpc';
import { ProviderError, UNAUTHORIZED, UNSUPPORTED, type Call, type Hex, type Sending } from './types';

export interface Options {
	/** Another wallet than the public one, for tests. */
	wallet?: string;
	/** Another node. */
	rpc?: string;
}

export interface Request {
	method: string;
	params?: any;
}

type Listener = (value: any) => void;

const CHAIN = quantity(kisinode.id);
const ACCOUNT = 'kisinode-account';

export class KisinodeProvider {
	readonly wallet: string;
	/** Asks the node. */
	readonly ask: Ask;
	readonly isKisinode = true;
	private listeners = new Map<string, Set<Listener>>();

	constructor({ wallet = WALLET, rpc = RPC }: Options = {}) {
		this.wallet = wallet;
		this.ask = client(rpc);
	}

	/** The connected account, if there is one. */
	get account(): Hex | undefined {
		return (localStorage.getItem(ACCOUNT) as Hex | null) ?? undefined;
	}

	private set account(account: Hex | undefined) {
		if (account === this.account) return;
		if (account) localStorage.setItem(ACCOUNT, account);
		else localStorage.removeItem(ACCOUNT);
		this.emit('accountsChanged', account ? [account] : []);
	}

	/** Asks the wallet for something that needs the user. */
	async askWallet<T>(
		method: string,
		params: Record<string, unknown> | Promise<Record<string, unknown>> = {}
	): Promise<T> {
		try {
			return await askWallet<T>(this.wallet, method, params);
		} catch (error) {
			// The user has disconnected this site, or has another wallet now
			if ((error as ProviderError).code === UNAUTHORIZED) this.account = undefined;
			throw error;
		}
	}

	private from(claimed?: string): Hex {
		const { account } = this;
		if (!account || (claimed && claimed.toLowerCase() !== account)) {
			throw new ProviderError(UNAUTHORIZED, 'this account is not connected. Ask for eth_requestAccounts');
		}
		return account;
	}

	private send(from: string | undefined, calls: Call[], sending: Sending): Promise<Hex> {
		const wish = { from: this.from(from), calls: plainCalls(calls), private: sending.private === true };
		return this.askWallet<Hex>('send', wish);
	}

	request = async ({ method, params = [] }: Request): Promise<any> => {
		const [first, second] = Array.isArray(params) ? params : [params];
		switch (method) {
			case 'eth_chainId':
				return CHAIN;
			case 'net_version':
				return String(kisinode.id);
			case 'eth_accounts':
				return this.account ? [this.account] : [];
			case 'eth_requestAccounts':
				this.account ??= (await this.askWallet<{ account: Hex }>('connect')).account;
				return [this.account];
			case 'eth_coinbase':
				return this.account ?? null;

			case 'eth_sendTransaction': {
				if (!first?.to) {
					const message = 'a website cannot deploy contracts. Use the wallet, or a factory';
					throw new ProviderError(UNSUPPORTED, message);
				}
				return this.send(
					first.from,
					[{ to: first.to, value: first.value, data: first.data ?? first.input }],
					first
				);
			}
			case 'personal_sign':
				return this.askWallet<Hex>('signMessage', { from: this.from(second), message: first });
			case 'eth_signTypedData_v4': {
				const data = typeof second === 'string' ? second : JSON.stringify(second);
				return this.askWallet<Hex>('signTypedData', { from: this.from(first), data });
			}

			// EIP-5792: several calls at once
			case 'wallet_getCapabilities':
				return { [CHAIN]: { atomic: { status: 'supported' } } };
			case 'wallet_sendCalls':
				return { id: await this.send(first.from, first.calls, first) };
			case 'wallet_getCallsStatus': {
				const receipt = await this.ask('eth_getTransactionReceipt', first);
				const status = receipt ? (receipt.status === '0x1' ? 200 : 500) : 100;
				const about = { version: '2.0.0', id: first, chainId: CHAIN, atomic: true };
				return { ...about, status, receipts: receipt ? [receipt] : undefined };
			}
			case 'wallet_showCallsStatus':
				window.open(`${kisinode.blockExplorers.default.url}/tx/${first}`, '_blank', 'noopener');
				return null;

			case 'wallet_switchEthereumChain':
			case 'wallet_addEthereumChain':
				if (BigInt(first?.chainId ?? 0) === BigInt(kisinode.id)) return null;
				throw new ProviderError(4902, 'this wallet only knows Kisinode');
			case 'wallet_requestPermissions':
				await this.request({ method: 'eth_requestAccounts' });
				return [{ parentCapability: 'eth_accounts' }];
			case 'wallet_getPermissions':
				return this.account ? [{ parentCapability: 'eth_accounts' }] : [];
			case 'wallet_revokePermissions':
				this.account = undefined;
				return null;

			case 'eth_sign':
			case 'eth_signTransaction':
			case 'eth_sendRawTransaction':
			case 'eth_signTypedData':
			case 'eth_signTypedData_v3':
				throw new ProviderError(UNSUPPORTED, `${method} is not possible with a post-quantum wallet`);
		}
		if (method.startsWith('wallet_')) throw new ProviderError(UNSUPPORTED, `${method} is not supported`);
		return this.ask(method, ...(Array.isArray(params) ? params : [params]));
	};

	on(event: string, listener: Listener): this {
		const all = this.listeners.get(event) ?? new Set();
		this.listeners.set(event, all.add(listener));
		return this;
	}

	removeListener(event: string, listener: Listener): this {
		this.listeners.get(event)?.delete(listener);
		return this;
	}

	private emit(event: string, value: unknown): void {
		this.listeners.get(event)?.forEach((listener) => listener(value));
	}
}

const ICON =
	'data:image/svg+xml,' +
	encodeURIComponent(
		'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><circle cx="256" cy="256" r="256" fill="#6C5CFF"/><path d="M234 80.5 234 431.5 93 350.1 93 161.9ZM278 217.9 278 80.5 397 149.2ZM300 256 419 187.3 419 324.7ZM278 294.1 397 362.8 278 431.5Z" fill="#fff" stroke="#fff" stroke-width="10" stroke-linejoin="round"/></svg>'
	);

/** Shows the wallet in the lists of other libraries (EIP-6963). */
export function announce(provider: KisinodeProvider): void {
	const info = {
		uuid: crypto.randomUUID(),
		name: 'Kisinode',
		icon: ICON,
		rdns: 'space.kevincode.kisinode'
	};
	const detail = Object.freeze({ info: Object.freeze(info), provider });
	const tell = () => dispatchEvent(new CustomEvent('eip6963:announceProvider', { detail }));
	addEventListener('eip6963:requestProvider', tell);
	tell();
}
