<script lang="ts">
	/** What the node in this browser does. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Lattice from '#lib/ui/Lattice.svelte';
	import Meter from '#lib/ui/Meter.svelte';
	import { roleOf } from '#lib/validator.ts';
	import { here } from '#lib/view.ts';
	import Facts from '../Facts.svelte';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/overview.ts';

	const ROWS = 3;
	const COLUMNS = 30;

	let { flex }: { flex?: string } = $props();

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	const role = $derived(roleOf(status?.validator));
	const connected = $derived.by(() => {
		const servers = app.links.filter(({ kind }) => kind === 'server').length;
		const browsers = app.links.length - servers;
		const parts = [servers && text.servers(servers), browsers && text.browsers(browsers)];
		return parts.filter(Boolean).join(', ') || text.nobody;
	});
</script>

{#snippet aside()}<a class="link" href={here('/node')}>{text.details}</a>{/snippet}

<Panel title={status?.syncing ? `${t().home.catchingUp} ${app.progress}%` : text.node} {aside} {flex}>
	{#if status}
		<Lattice slots={app.slots} rows={ROWS} columns={COLUMNS} newest={status.height} />
		<p class="small muted note">
			{#if !status.syncing}
				{text.slots(ROWS * COLUMNS, status.slotSeconds)}
			{:else if status.snapshot === null}
				{t().home.catchingUpText}
			{:else}
				{t().home.snapshotText}
			{/if}
		</p>
		{#if status.syncing}<Meter share={app.progress / 100} />{/if}
		<Facts>
			{#if role}
				<Fact label={t().stake.validator}><a href={here('/validator/run')}>{role}</a></Fact>
			{/if}
			<Fact label={text.stored}>
				{formatInteger(Math.max(0, status.height - status.firstBlock + 1))}
			</Fact>
			<Fact label={text.connected}>{connected}</Fact>
			<Fact label={text.checked}>
				{status.height > 0 ? formatAgo(status.time, app.now) : '–'}
			</Fact>
		</Facts>
	{/if}
</Panel>

<style>
	.note {
		margin: 8px 0 4px;
	}
</style>
