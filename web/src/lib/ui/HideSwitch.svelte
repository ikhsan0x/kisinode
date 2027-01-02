<script lang="ts">
	/** Lets people choose that only validators see a transaction before it is in a block. */
	import { t } from '#lib/i18n/index.svelte.ts';
	import Switch from './Switch.svelte';

	let { on = $bindable() }: { on: boolean } = $props();
</script>

<div class="card">
	<div class="line">
		<b>{t().hidden.title}</b>
		<Switch {on} label={t().hidden.title} onchange={(next) => (on = next)} />
	</div>
	<p class="small muted">{on ? t().hidden.on : t().hidden.off}</p>
</div>

<style>
	.line {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}

	b {
		font-weight: 600;
	}
</style>
