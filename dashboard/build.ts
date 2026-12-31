/** Puts the page into one file, which `kisinode` carries inside. The result is committed,
 * so that building the node needs no Bun. */
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

const root = import.meta.dir;
const read = (path: string) => Bun.file(join(root, 'build', path)).text();

let page = await read('index.html');
const style = page.match(/<link rel="stylesheet"[^>]*href="\/([^"]+)"[^>]*>/);
const script = page.match(/<script type="module"[^>]*src="\/([^"]+)"[^>]*><\/script>/);
if (!style || !script) throw new Error('the page has no style or no script');
const css = await read(style[1]);
const js = (await read(script[1])).trim();
if (/<\/?script/i.test(js)) throw new Error('the script would end the page');
// As functions, because `$` means something in a replacement
page = page.replace(style[0], () => `<style>${css.trim()}</style>`).replace(script[0], '');
page = page.replace('</body>', () => `<script type="module">${js}</script>\n\t</body>`);
if (/(src|href)="\/|url\((?!["']?data:)/.test(page.replace(js, ''))) throw new Error('something is not inside');

mkdirSync(join(root, 'dist'), { recursive: true });
await Bun.write(join(root, 'dist/index.html'), page);
console.log('dashboard', page.length, 'bytes,', Bun.gzipSync(Buffer.from(page)).length, 'compressed');
