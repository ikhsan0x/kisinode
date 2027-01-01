/** Signs without asking the user every time, within limits that they have allowed once. */
import { SessionKeys, ready } from './keys';
import { encodeBody, plainCalls, quantity, toBytes, toHex } from './encode';
import { kisinode } from './network';
import type { KisinodeProvider } from './provider';
import { forget, load, putBack, replace, reserve, type Stored } from './store';
import { ProviderError, UNAUTHORIZED, type Call, type Hex } from './types';

/** What the user has to agree to. */
export interface Limits {
	/** Seconds, 7 days at most. */
	duration: number;
	/** Most KISI that the session can spend, fees included. In the smallest unit. */
	limit: bigint;
	/** Most KISI that one transaction can cost besides what it pays, in the smallest unit.
	 * 0.1 KISI without it. */
	maxFee?: bigint;
	/** Whether it can send KISI to anybody. Better not. */
	payments?: boolean;
	/** What it can call. 8 contracts at most, with 8 functions each. */
	contracts?: {
		address: Hex;
		/** Such as `join()` or `transfer(address,uint256)`, or the first 4 bytes of the input. */
		functions: string[];
		/** Most tokens that it can send or allow others to take. No limit without it. */
		tokens?: bigint;
	}[];
}

/** What the node says about the next transaction. */
interface Prepared {
	chainId: Hex;
	nonce: Hex;
	gas: Hex;
	maxFeePerGas: Hex;
	maxPriorityFeePerGas: Hex;
}

/** Far more than a transaction costs as long as blocks are not full for a long time. */
const MAX_FEE = 10n ** 17n;

/** The node does not know a session that was opened a moment ago. */
const OPENING_MS = 60_000;

export class Session {
	private last: Promise<unknown> = Promise.resolve();

	private constructor(
		private readonly provider: KisinodeProvider,
		private readonly keys: SessionKeys,
		private readonly stored: Stored
	) {}

	get account(): Hex {
		return this.stored.account;
	}

	/** Unix time in seconds. */
	get expires(): number {
		return this.stored.expires;
	}

	/** Asks the user for a session, and waits until it is in a block. Call this from a click. */
	static async open(provider: KisinodeProvider, limits: Limits): Promise<Session> {
		const { account, ask } = provider;
		if (!account) throw new ProviderError(UNAUTHORIZED, 'connect the wallet first');
		let session: Session | undefined;
		let before: Stored | undefined;
		const prepare = async () => {
			// The keys only fit to the number of the transaction that opens the session
			const [number] = await Promise.all([ask<Hex>('eth_getTransactionCount', account, 'pending'), ready()]);
			const seed = crypto.getRandomValues(new Uint8Array(32));
			const keys = new SessionKeys(seed, toBytes(account), Number(number));
			const expires = Math.floor(Date.now() / 1000) + limits.duration;
			const root = toHex(keys.root());
			const maxFee = limits.maxFee?.toString();
			const stored = { account, number: Number(number), root, seed, expires, used: {}, maxFee };
			// First, because a session without its keys would be of no use
			before = await replace(stored);
			session = new Session(provider, keys, stored);
			const targets = (limits.contracts ?? []).map(async ({ address, functions, tokens }) => ({
				contract: address,
				functions: await Promise.all(functions.map((name) => selector(provider, name))),
				tokens: tokens === undefined ? null : quantity(tokens)
			}));
			return {
				from: account,
				number: stored.number,
				root,
				expires,
				limit: quantity(limits.limit),
				payments: limits.payments ?? false,
				targets: await Promise.all(targets)
			};
		};
		let hash: Hex;
		try {
			({ hash } = await provider.askWallet<{ hash: Hex }>('openSession', prepare()));
		} catch (error) {
			if (session) await putBack(session.stored, before);
			throw error;
		}
		await waitFor(provider, hash);
		return session!;
	}

	/** The session that this website has opened before, if it is still open. */
	static async restore(provider: KisinodeProvider): Promise<Session | null> {
		const { account } = provider;
		const stored = account && (await load(account));
		if (!stored || stored.expires <= Date.now() / 1000) return null;
		const open = await provider.ask<{ root: Hex }[]>('kisi_getSessions', account, 'latest');
		if (!open.some(({ root }) => root === stored.root)) return null;
		await ready();
		const keys = new SessionKeys(stored.seed, toBytes(stored.account), stored.number);
		return new Session(provider, keys, stored);
	}

	/** KISI that it can still spend, in the smallest unit. */
	async left(): Promise<bigint> {
		const open = await this.provider.ask<{ root: Hex; left: Hex }[]>('kisi_getSessions', this.account, 'latest');
		const own = open.find(({ root }) => root === this.stored.root);
		return BigInt(own?.left ?? 0);
	}

	/** Sends one transaction with these calls, without asking the user. Resolves to its
	 * hash as soon as the node has it. */
	send(calls: Call[]): Promise<Hex> {
		// One after the other, since each needs the number after the one before
		const sent = this.last.then(() => this.sendNow(calls));
		this.last = sent.catch(() => {});
		return sent;
	}

	private async sendNow(calls: Call[]): Promise<Hex> {
		const { account, number, maxFee } = this.stored;
		const { ask } = this.provider;
		const wanted = { from: account, calls: plainCalls(calls), session: true };
		const prepared = await ask<Prepared>('kisi_prepareTransaction', wanted);
		// Or somebody could use the signature on that network
		if (Number(prepared.chainId) !== kisinode.id) {
			throw new ProviderError(-32000, 'the node belongs to another network');
		}
		// The node names the price, and nobody looks at it before this signs
		const fee = BigInt(prepared.gas) * BigInt(prepared.maxFeePerGas);
		const most = BigInt(maxFee ?? MAX_FEE);
		if (fee > most) throw new ProviderError(-32000, `the fee could be ${fee}, and at most ${most} is allowed`);
		const body = encodeBody({
			chainId: BigInt(prepared.chainId),
			nonce: BigInt(prepared.nonce),
			from: account,
			gas: BigInt(prepared.gas),
			maxFeePerGas: BigInt(prepared.maxFeePerGas),
			maxPriorityFeePerGas: BigInt(prepared.maxPriorityFeePerGas),
			calls
		});
		const signed = this.keys.sign(body);
		const [id, transaction] = [toHex(signed.slice(0, 32)), toHex(signed.slice(32))];
		const key = Number(prepared.nonce) - number - 1;
		// Before anybody can see the signature. Two of the same key give the key away
		if (!(await reserve(this.stored, key, id))) {
			const message = 'an earlier transaction of this session got lost. Send this one with the wallet';
			throw new ProviderError(-32000, message);
		}
		return ask<Hex>('kisi_sendTransaction', transaction);
	}

	/** Ends it before its time. Asks the user. */
	async close(): Promise<void> {
		const { account, number } = this.stored;
		await this.provider.askWallet('closeSession', { from: account, number });
		await forget(account);
	}

	/** Waits until a transaction is in a block. Fails if a contract has refused it. */
	wait(hash: Hex): Promise<any> {
		return waitFor(this.provider, hash);
	}
}

async function waitFor({ ask }: KisinodeProvider, hash: Hex): Promise<any> {
	for (const start = Date.now(); Date.now() - start < OPENING_MS; ) {
		const receipt = await ask('eth_getTransactionReceipt', hash);
		if (receipt?.status === '0x1') return receipt;
		if (receipt) throw new ProviderError(3, 'the contract has refused the transaction');
		await new Promise((resolve) => setTimeout(resolve, 1_000));
	}
	throw new ProviderError(-32000, 'the transaction is still not in a block');
}

/** The first 4 bytes of the input of a function. */
async function selector({ ask }: KisinodeProvider, name: string): Promise<Hex> {
	if (/^0x[0-9a-f]{8}$/i.test(name)) return name.toLowerCase() as Hex;
	if (!/^\w+\([\w,()[\]]*\)$/.test(name)) throw new Error(`${name} is not a function such as join()`);
	const hash = await ask<Hex>('web3_sha3', toHex(new TextEncoder().encode(name)));
	return hash.slice(0, 10) as Hex;
}
