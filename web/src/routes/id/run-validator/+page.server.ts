import { isReleased } from '#lib/server/release.ts';

export const load = () => ({ released: isReleased() });
