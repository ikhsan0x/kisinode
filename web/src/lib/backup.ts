import { app } from './app.svelte';
import { shortAddress } from './format';
import { usePasskey } from './passkey';

/** The secret of the passkey, for actions that also need a new password. */
export const askPasskey = async () => (await usePasskey(app.passkey!.id)).secret;

/** Downloads the same file that the command line wallet reads. A wallet with a passkey
 * needs a password for it. */
export async function saveWallet(password?: string): Promise<void> {
	const fresh = password === undefined ? undefined : { key: await askPasskey(), password };
	const vault = await app.call('exportWallet', fresh);
	const url = URL.createObjectURL(new Blob([new Uint8Array(vault)]));
	const link = document.createElement('a');
	link.href = url;
	link.download = `kisinode-${shortAddress(app.address).replace('…', '-')}.kisi`;
	link.click();
	URL.revokeObjectURL(url);
}
