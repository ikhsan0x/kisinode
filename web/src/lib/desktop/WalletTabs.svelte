<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import SubTabs from './SubTabs.svelte';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/wallet.ts';

	const text = $derived(pick(texts));
</script>

<SubTabs
	label={text.title}
	tabs={[
		{ href: here('/send'), label: t().send.title },
		{ href: here('/receive'), label: t().receive.title },
		{ href: here('/history'), label: text.activity },
		{ href: here('/settings/contacts'), label: t().contacts.title },
		{ href: here('/names'), label: t().names.title }
	]}
/>
