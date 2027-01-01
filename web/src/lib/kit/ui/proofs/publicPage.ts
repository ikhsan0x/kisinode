import { resolve } from '$app/paths';

/** Where everybody can check a proof, on the website that is open now. */
export const publicPage = (): string => new URL(resolve('/proof'), location.origin).href;
