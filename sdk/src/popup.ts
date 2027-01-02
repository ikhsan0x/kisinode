/** Asks the wallet of the user in a window of its own. See kips/kip-7.md. */
import { BLOCKED, ProviderError, REJECTED } from './types';

const SIZE = { width: 420, height: 720 };

/** How often the window has to be found closed before it counts as a refusal. */
const LAST_LOOK = 4;

/** Has to be called from a click, or the browser does not open the window. So it opens at
 * once, even if `params` take a moment longer. */
export function askWallet<T>(
	wallet: string,
	method: string,
	params: unknown | Promise<unknown>
): Promise<T> {
	const left = Math.max(0, screenX + (outerWidth - SIZE.width) / 2);
	const top = Math.max(0, screenY + (outerHeight - SIZE.height) / 2);
	const features = `popup,width=${SIZE.width},height=${SIZE.height},left=${left},top=${top}`;
	const popup = window.open(`${wallet}/connect`, 'kisinode', features);
	if (!popup) {
		const message = 'the browser has blocked the window of the wallet. Ask for it with a click';
		return Promise.reject(new ProviderError(BLOCKED, message));
	}
	const { origin } = new URL(wallet);
	const id = crypto.randomUUID();
	return new Promise((resolve, reject) => {
		const end = () => {
			clearInterval(timer);
			removeEventListener('message', hear);
		};
		const hear = ({ source, origin: from, data }: MessageEvent) => {
			if (source !== popup || from !== origin || data?.kisinode !== 1) return;
			if (data.type === 'ready') {
				Promise.resolve(params).then(
					(params) => popup.postMessage({ kisinode: 1, type: 'request', id, method, params }, origin),
					(error) => {
						end();
						popup.close();
						reject(error);
					}
				);
			} else if (data.type === 'answer' && data.id === id) {
				end();
				const { result, error } = data;
				if (error) reject(new ProviderError(error.code, error.message));
				else resolve(result);
			}
		};
		addEventListener('message', hear);
		// Nobody tells when a window is closed. The wallet closes its own right after the answer,
		// which can arrive later than that on a busy computer
		let looks = 0;
		const timer = setInterval(() => {
			if (!popup.closed || ++looks < LAST_LOOK) return;
			end();
			reject(new ProviderError(REJECTED, 'the user has closed the wallet'));
		}, 400);
	});
}
