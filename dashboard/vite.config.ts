import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [svelte({ compilerOptions: { runes: true } })],
	// Colors, icons and shapes come from the website
	server: { fs: { allow: ['..'] } },
	// Fonts and pictures go into the one file that the node serves
	build: { outDir: 'build', assetsInlineLimit: 1_000_000, cssCodeSplit: false, modulePreload: false }
});
