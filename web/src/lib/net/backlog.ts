/** What peers have sent and the worker has not handled yet. Messages to a worker wait in a
 * queue without an end, so somebody who sends faster than it works would fill the memory. */

/** Far more than a whole answer to this node, which is 17 messages with 2 MB. */
const MAX_MESSAGES = 1_000;
const MAX_BYTES = 12_000_000;

/** Messages and bytes of one peer. */
export type Handled = [peer: number, messages: number, bytes: number];

export class Backlog {
	private waiting = new Map<number, { messages: number; bytes: number }>();

	/** Whether the peer may still send so much. */
	add(peer: number, bytes: number): boolean {
		const now = this.waiting.get(peer) ?? { messages: 0, bytes: 0 };
		now.messages += 1;
		now.bytes += bytes;
		this.waiting.set(peer, now);
		return now.messages <= MAX_MESSAGES && now.bytes <= MAX_BYTES;
	}

	handled(all: Handled[]): void {
		for (const [peer, messages, bytes] of all) {
			const now = this.waiting.get(peer);
			if (!now) continue;
			now.messages -= messages;
			now.bytes -= bytes;
		}
	}

	forget(peer: number): void {
		this.waiting.delete(peer);
	}
}

/** The same in the worker, which does not tell about every single message. */
export class Receipts {
	private handled = new Map<number, [messages: number, bytes: number]>();
	private messages = 0;

	/** Whether it is time to tell, also if no timer gets a turn between the messages. */
	add(peer: number, bytes: number): boolean {
		const [messages, sum] = this.handled.get(peer) ?? [0, 0];
		this.handled.set(peer, [messages + 1, sum + bytes]);
		this.messages += 1;
		return this.messages >= 200;
	}

	/** All since the last time. */
	take(): Handled[] {
		const all = [...this.handled].map(([peer, [messages, bytes]]): Handled => [peer, messages, bytes]);
		this.handled.clear();
		this.messages = 0;
		return all;
	}
}
