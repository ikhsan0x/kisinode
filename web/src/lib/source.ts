/** Where the code of this site is. The license asks for the exact version, so the link
 * names the commit that this page was built from. */
export const REPOSITORY = 'https://github.com/ikhsan0x/kisinode';
export const SOURCE = `${REPOSITORY}/tree/${__COMMIT__}`;
export const LICENSE = `${REPOSITORY}/blob/${__COMMIT__}/LICENSE`;
/** A file or a folder of the repository, as it was when this page was built. */
export const source = (path: string, directory = false) =>
	`${REPOSITORY}/${directory ? 'tree' : 'blob'}/${__COMMIT__}/${path}`;
/** What other websites load to talk to the wallet. Built from `sdk/`. */
export const LIBRARY = 'https://kisinode.kevincode.space/sdk/0.1/kisinode.js';
