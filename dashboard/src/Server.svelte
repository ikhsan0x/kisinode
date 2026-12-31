<script lang="ts">
	import Command from './Command.svelte';
	import Load from './Load.svelte';
	import { settings, span, t } from './texts.svelte';
	import type { State } from './types';
	import Update from './Update.svelte';
	import Vitals from './Vitals.svelte';

	let { state }: { state: State } = $props();

	const number = (n: number) => new Intl.NumberFormat(settings.language).format(n);
</script>

{#if state.machine}
	<Vitals machine={state.machine} />
	<section class="panel">
		<h2>{t().server.now}</h2>
		<Load />
	</section>
{/if}
<div class="columns">
	<section class="panel">
		<h2>{t().server.node}</h2>
		<dl class="facts">
			<div><dt>{t().server.version}</dt><dd>{state.version}</dd></div>
			<div><dt>{t().server.block}</dt><dd>{number(state.node.height)}</dd></div>
			<div><dt>{t().server.nodes}</dt><dd>{number(state.node.peers)}</dd></div>
			{#if state.machine}<div><dt>{t().server.on}</dt><dd>{span(state.machine.uptime)}</dd></div>{/if}
		</dl>
		<Update {state} />
	</section>
	<section class="panel commands">
		<h2>{t().server.messages}</h2>
		<Command text="sudo journalctl -u kisinode -n 50" />
		<h2>{t().server.restart}</h2>
		<Command text="sudo systemctl restart kisinode" />
	</section>
</div>

<style>
	.commands {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.commands h2:not(:first-child) {
		margin-top: 14px;
	}
</style>
