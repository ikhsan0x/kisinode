// Runs before the first paint, or a light page would flash dark. Mirrors
// `applyTheme` in src/lib/settings.svelte.ts
try {
	const { theme, night } = JSON.parse(localStorage.getItem('kisinode-settings') ?? '{}');
	const light = matchMedia('(prefers-color-scheme: light)').matches;
	if (theme === 'light' || (theme === 'system' && light)) {
		document.documentElement.dataset.theme = 'light';
	} else if (night === 'black') {
		document.documentElement.dataset.theme = night;
	}
} catch {
	// Settings are not readable, so the default applies
}
