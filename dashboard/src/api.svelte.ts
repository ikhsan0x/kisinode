import { create, prove, type Purpose } from './passkey';
import type { Action, Proof, State, Uptime } from './types';

const PAGE_HEADER = 'x-kisi-page';
const EVERY_MS = 3_000;
/** Ten minutes. */
const MOST_SAMPLES = 200;
const SITE = 'https://kisinode.kevincode.space';
const SCAN = 'https://kisiscan.kevincode.space';

/** `null` as soon as the node wants the code. */
class Node {
	state = $state.raw<State | null>();
	/** Since the node does not answer anymore. */
	lost = $state(false);
	/** Whether the node did not hear the last wish to log out. Then the session goes on for
	 * hours, and the page must not look as if it was over. */
	stillOpen = $state(false);
	uptime = $state.raw<Uptime>();
	/** The newest version of the program, if it could be asked. */
	newest = $state<string>();
	/** What the server was doing at each answer, the newest last. Only while the page is open. */
	history = $state.raw<{ time: number; cpu: number; memory: number }[]>([]);
	private timer: ReturnType<typeof setTimeout> | undefined;

	start(): () => void {
		const wake = () => document.visibilityState === 'visible' && this.refresh();
		document.addEventListener('visibilitychange', wake);
		void this.refresh();
		const slow = setInterval(() => document.visibilityState === 'visible' && this.askOthers(), 60_000);
		return () => {
			document.removeEventListener('visibilitychange', wake);
			clearTimeout(this.timer);
			clearInterval(slow);
		};
	}

	async refresh() {
		clearTimeout(this.timer);
		try {
			const response = await fetch('/api/state', { headers: pageHeader(), signal: AbortSignal.timeout(10_000) });
			if (response.status === 401) this.state = null;
			else if (!response.ok) throw new Error();
			else {
				const before = this.state;
				const state: State = await response.json();
				this.state = state;
				const { machine } = state;
				if (machine) {
					const memory = (machine.memoryUsed / machine.memoryTotal) * 100;
					const sample = { time: state.now, cpu: machine.cpu ?? 0, memory };
					this.history = [...this.history.slice(1 - MOST_SAMPLES), sample];
				}
				// Also once it has registered, because then there are check-ins to look up
				if (!before || (!before.validator && state.validator)) void this.askOthers();
			}
			this.lost = false;
		} catch {
			this.lost = true;
		}
		// Nobody looks at a hidden page, and nothing changes while the code is missing
		clearTimeout(this.timer);
		if (this.state !== null && document.visibilityState === 'visible') {
			this.timer = setTimeout(() => this.refresh(), EVERY_MS);
		}
	}

	/** `true`, or why not. */
	async login(proof: Proof): Promise<true | 'wrong' | 'many' | 'lost'> {
		const response = await post('/api/login', proof).catch(() => null);
		if (!response) return 'lost';
		if (response.status === 429) return 'many';
		if (!response.ok) return 'wrong';
		localStorage.setItem(PAGE_HEADER, response.headers.get(PAGE_HEADER) ?? '');
		await this.refresh();
		return true;
	}

	async logout() {
		const response = await post('/api/logout', {}).catch(() => null);
		this.stillOpen = !response?.ok;
		if (this.stillOpen) return;
		localStorage.removeItem(PAGE_HEADER);
		this.state = null;
	}

	/** The highest fee. Throws what the node has against it. */
	async quote(action: Action): Promise<string> {
		return (await this.ask('/api/quote', action)).fee;
	}

	/** `fee` is the highest one that was shown, and the node signs no higher one. */
	async act(action: Action, proof?: Proof, fee?: string) {
		await this.ask('/api/action', { action, proof, fee });
		await this.refresh();
	}

	private challenge = async (purpose: Purpose): Promise<string> =>
		(await this.ask('/api/passkey/challenge', purpose)).challenge;

	/** Asks for the finger. */
	async finger(purpose: Purpose): Promise<Proof> {
		const known = this.state?.passkeys?.map(({ id }) => id) ?? [];
		return { passkey: await prove(this.challenge, purpose, known) };
	}

	/** The code shows that it is really the owner, and not only an open page. */
	async addPasskey(code: string) {
		const known = this.state?.passkeys?.map(({ id }) => id) ?? [];
		const owner = this.state?.wallet?.address ?? 'Kisinode';
		await this.ask('/api/passkey/add', { code, ...(await create(this.challenge, code, owner, known)) });
		await this.refresh();
	}

	/** With the code if there is one, else with a finger. */
	async removePasskey(id: string, code: string) {
		const proof: Proof = code ? { code } : await this.finger({ for: 'remove', id });
		await this.ask('/api/passkey/remove', { id, proof });
		await this.refresh();
	}

	private async ask(path: string, body: object) {
		const response = await post(path, body);
		const answer = await response.json().catch(() => ({}));
		if (response.status === 401 && this.state) this.state = null;
		if (response.status === 429) throw new Error('many');
		if (!response.ok) throw new Error(answer.message ?? String(response.status));
		return answer;
	}

	/** The history of check-ins and the newest version. Both are only for information, so it
	 * does not matter if they fail. */
	private async askOthers() {
		const address = this.state?.wallet?.address;
		if (!address) return;
		const options: RequestInit = { credentials: 'omit', referrerPolicy: 'no-referrer' };
		const get = async (url: string) => (await fetch(url, options)).json().catch(() => null);
		const release = get(`${SITE}/release.json`).catch(() => null);
		const scan = this.state?.validator ? await get(`${SCAN}/api/v1/validators`).catch(() => null) : null;
		const own = scan?.validators?.find((other: { address: string }) => other.address === address);
		if (typeof own?.uptime?.hours === 'string') this.uptime = own.uptime;
		this.newest = (await release)?.version ?? this.newest;
	}
}

/** The cookie also goes to other programs on this machine. Only this page can read what is
 * stored here, so the node wants both. */
const pageHeader = (): Record<string, string> => {
	const secret = localStorage.getItem(PAGE_HEADER);
	return secret ? { [PAGE_HEADER]: secret } : {};
};

function post(path: string, body: object): Promise<Response> {
	const headers = { 'content-type': 'application/json', ...pageHeader() };
	return fetch(path, { method: 'POST', headers, body: JSON.stringify(body) });
}

export const node = new Node();
