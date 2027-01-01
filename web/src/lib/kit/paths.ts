import { app } from '../app.svelte';
import type { Path } from '../view';

/** Where a token is created. Networks without the contracts for it have the old page. */
export const createTokenPath = (): Path => (app.kit ? '/tokens' : '/contracts/token');
