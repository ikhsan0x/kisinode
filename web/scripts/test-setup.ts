/** Compiles modules with runes for `bun test`, and replaces what only SvelteKit has. The
 * result is the one for servers: values without any reaction to changes. */
import { mock } from 'bun:test';
import { compileModule } from 'svelte/compiler';

const typescript = new Bun.Transpiler({ loader: 'ts' });

Bun.plugin({
	name: 'runes',
	setup(build) {
		build.onLoad({ filter: /\.svelte\.ts$/ }, async ({ path }) => {
			const source = typescript.transformSync(await Bun.file(path).text());
			const { js } = compileModule(source, { filename: path, generate: 'server' });
			return { contents: js.code, loader: 'js' };
		});
	}
});

mock.module('$app/paths', () => ({ resolve: (path: string) => path }));
mock.module('$app/state', () => ({ page: { url: new URL('https://kisinode.test/app') } }));
mock.module('$app/navigation', () => ({ goto: async () => {} }));
mock.module('$app/environment', () => ({ browser: false }));
