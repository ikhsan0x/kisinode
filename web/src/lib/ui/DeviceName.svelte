<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Uptime } from '#lib/kisiscan.svelte.ts';
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	/** What a validator runs on, as it says itself. */
	let { device }: { device: Uptime['device'] } = $props();

	const ICONS: Record<Uptime['device'], IconName> = {
		server: 'server',
		desktop: 'screen',
		phone: 'phone',
		app: 'android',
		browser: 'globe'
	};
</script>

<span title={t().validator.deviceNote}>
	<Icon name={ICONS[device] ?? 'globe'} size={17} width={1.8} />
	{t().validator.devices[device] ?? device}
</span>

<style>
	span {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		vertical-align: middle;
	}
</style>
