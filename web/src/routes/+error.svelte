<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import logo from '#lib/assets/logo.svg';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';

	$effect(() => settings.applyTheme());
</script>

<svelte:head>
	<title>{t().lost.title} | Kisinode</title>
</svelte:head>

<main class="prose">
	<img src={logo} alt="" width="72" height="72" />
	<h1>{page.status === 404 ? t().lost.title : t().start.crashedTitle}</h1>
	<p>{page.status === 404 ? t().lost.text : t().errors.unexpected}</p>
	<p><a class="button" href={resolve('/app')}>{t().lost.app}</a></p>
	<p><a href={resolve('/')}>{t().lost.home}</a></p>
</main>
