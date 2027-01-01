/** The same wallet and node have two websites: `/app` for phones, and `/desktop` for
 * computers. Most pages exist in both, at the same path below. */
import { resolve } from '$app/paths';
import { page } from '$app/state';

/** Paths of pages, without `/app` or `/desktop`. */
export type Path =
	| ''
	| '/address'
	| '/block'
	| '/contracts'
	| '/contracts/deploy'
	| '/contracts/token'
	| '/contracts/use'
	| '/explore'
	| '/explore/blocks'
	| '/explore/transactions'
	| '/history'
	| '/map'
	| '/more'
	| '/names'
	| '/node'
	| '/proofs'
	| '/proofs/check'
	| '/proofs/issue'
	| '/proofs/one'
	| '/receive'
	| '/restore'
	| '/send'
	| '/settings'
	| '/settings/about'
	| '/settings/contacts'
	| '/settings/help'
	| '/settings/language'
	| '/settings/notifications'
	| '/settings/phrase'
	| '/settings/security'
	| '/settings/sessions'
	| '/settings/sites'
	| '/shared'
	| '/shared/new'
	| '/shared/people'
	| '/shared/proposal'
	| '/shared/propose'
	| '/shared/wallet'
	| '/stake'
	| '/stake/delegate'
	| '/token'
	| '/tokens'
	| '/tokens/collection'
	| '/tokens/collections'
	| '/tokens/collections/new'
	| '/tokens/make'
	| '/tokens/unique'
	| '/tokens/unique/one'
	| '/transaction'
	| '/validator'
	| '/validator/run'
	| '/welcome'
	| DesktopPath;

/** Pages that only computers have. */
export type DesktopPath = '/developer' | '/developer/random' | '/developer/scheduled' | '/explore/accounts' | '/explore/tokens';

const ONLY_DESKTOP: string[] = ['/developer', '/developer/random', '/developer/scheduled', '/explore/accounts', '/explore/tokens'] satisfies DesktopPath[];
/** From this width on, there is enough room for the menu and two columns. */
export const WIDE = '(min-width: 1000px)';

export const isDesktop = (): boolean => /^\/desktop(\/|$)/.test(page.url.pathname);

/** The address of a page on the website that is open now. */
export const here = (path: Path): string => address(`${isDesktop() ? '/desktop' : '/app'}${path}`);

/** Only the pages of this file can be written here, and all of them exist. */
const address = (path: string): string => resolve(path as '/app');

/** The same page on the other website. */
export function other(url: { pathname: string; search: string }): string {
	const path = url.pathname.replace(/^\/(app|desktop)/, '').replace(/\/$/, '');
	// The menu of a computer is always there
	if (!isDesktop()) return address(path === '/more' ? '/desktop' : `/desktop${path}`) + url.search;
	return address(ONLY_DESKTOP.includes(path) ? '/app' : `/app${path}`) + url.search;
}
