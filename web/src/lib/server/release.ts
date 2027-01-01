/** Whether the installer already knows a release that it can download. */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/** The build and the tests both run in `web/`. */
const INSTALLER = resolve(process.cwd(), 'static/install.sh');

/** The template of `install.sh` has the version 0.0.0 until the first release is filled in. */
export function isReleased(installer = readFileSync(INSTALLER, 'utf8')): boolean {
	const version = /^VERSION=(\S+)$/m.exec(installer)?.[1];
	if (!version) throw new Error('install.sh has no line VERSION=');
	return version !== '0.0.0';
}
