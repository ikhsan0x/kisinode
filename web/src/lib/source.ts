/** Where the code of this site is. The license asks for the exact version, so the link
 * names the commit that this page was built from. */
export const REPOSITORY = 'https://github.com/ikhsan0x/kisinode';
export const SOURCE = `${REPOSITORY}/tree/${__COMMIT__}`;
export const LICENSE = `${REPOSITORY}/blob/${__COMMIT__}/LICENSE`;
/** Proposals for changes of the network, see kips/kip-1.md. */
export const KIPS = `${SOURCE}/kips`;
export const GUIDE = `${REPOSITORY}/blob/${__COMMIT__}/docs/DAPPS.md`;
/** What other websites load to talk to the wallet. Built from `sdk/`. */
export const LIBRARY = 'https://kisinode.kevincode.space/sdk/0.1/kisinode.js';
/** The contracts that every network has, for developers. */
export const CONTRACTS_GUIDE = `${REPOSITORY}/blob/${__COMMIT__}/docs/CONTRACTS.md#contracts-that-every-network-will-have`;
