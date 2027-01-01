<script lang="ts">
	/** Finds pages, people and everything on the chain, without the mouse. */
	import { t } from '#lib/i18n/index.svelte.ts';
	import { goto } from '$app/navigation';
	import { nameIn } from '#lib/activity.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo, movedBy, shortAddress } from '#lib/format.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { find } from '#lib/search.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import type { IconName } from '#lib/ui/icons.ts';
	import { here } from '#lib/view.ts';
	import * as texts from './texts/frame.ts';
	import { pick } from './texts/index.ts';

	let { onclose }: { onclose: () => void } = $props();

	const text = $derived(pick(texts));
	const menu = $derived(pick(common).menu);
	const words = $derived(text.palette);
	/** Of each kind, as long as nothing was typed. */
	const FEW = 5;

	interface Entry {
		group: string;
		name: string;
		note?: string;
		icon: IconName;
		/** Where it leads, or what it does. */
		act: string | (() => void | Promise<void>);
	}

	let query = $state('');
	let chosen = $state(0);
	let missing = $state(false);

	const all = $derived<Entry[]>([
		{ group: words.commands, name: words.send, icon: 'up', act: here('/send') },
		{ group: words.commands, name: words.receive, icon: 'down', act: here('/receive') },
		{ group: words.commands, name: words.delegate, icon: 'shield', act: here('/stake/delegate') },
		{ group: words.commands, name: words.token, icon: 'plus', act: here('/tokens') },
		{ group: words.commands, name: words.deploy, icon: 'file', act: here('/contracts/deploy') },
		{ group: words.commands, name: words.session, icon: 'clock', act: here('/settings/sessions') },
		{ group: words.commands, name: words.console, icon: 'terminal', act: here('/developer') },
		{ group: words.commands, name: words.dark, icon: 'moon', act: () => settings.setLook('black') },
		{ group: words.commands, name: words.dim, icon: 'moon', act: () => settings.setLook('dim') },
		{ group: words.commands, name: words.light, icon: 'eye', act: () => settings.setLook('light') },
		{ group: words.pages, name: text.overview, icon: 'grid', act: here('') },
		{ group: words.pages, name: text.wallet, icon: 'coin', act: here('/send') },
		{ group: words.pages, name: t().names.title, icon: 'file', act: here('/names') },
		{ group: words.pages, name: text.staking, icon: 'shield', act: here('/stake') },
		{ group: words.pages, name: menu.shared, icon: 'people', act: here('/shared') },
		{ group: words.pages, name: menu.tokens, icon: 'node', act: here('/tokens') },
		{ group: words.pages, name: menu.proofs, icon: 'file', act: here('/proofs') },
		{ group: words.pages, name: text.contracts, icon: 'code', act: here('/contracts') },
		{ group: words.pages, name: text.explorer, icon: 'search', act: here('/explore') },
		{ group: words.pages, name: text.network, icon: 'globe', act: here('/node') },
		{ group: words.pages, name: text.security, icon: 'lock', act: here('/settings/security') },
		{ group: words.pages, name: text.settings, icon: 'settings', act: here('/settings') },
		...settings.stored.contacts.map(({ name, address }) => ({
			group: words.people,
			name: words.sendTo(name),
			note: shortAddress(address),
			icon: 'people' as const,
			act: `${here('/send')}?to=${address}`
		})),
		...settings.stored.contracts.map(({ name, address }) => ({
			group: words.contracts,
			name,
			note: shortAddress(address),
			icon: 'file' as const,
			act: `${here('/contracts/use')}?a=${address}`
		})),
		...app.history.slice(0, 200).map((tx) => {
			const { text, incoming } = movedBy(tx, app.address);
			const moved = tx.failed ? '' : text;
			return {
				group: words.activity,
				name: `${moved && `${incoming ? '+' : '−'}${moved}, `}${nameIn(tx, app.address)}`,
				note: tx.failed
					? t().transaction.failed
					: tx.time === null
						? undefined
						: formatAgo(tx.time, app.now),
				icon: incoming ? ('down' as const) : ('up' as const),
				act: `${here('/transaction')}?id=${tx.id}`
			};
		})
	]);

	const entries = $derived.by(() => {
		const wanted = query.trim().toLowerCase();
		const counts = new Map<string, number>();
		const fitting = all.filter(({ group, name, note }) => {
			if (wanted && !`${name} ${note ?? ''}`.toLowerCase().includes(wanted)) return false;
			if (!wanted && group !== words.commands) return false;
			const count = (counts.get(group) ?? 0) + 1;
			counts.set(group, count);
			return count <= (wanted ? FEW : 7);
		});
		// Something with a digit may be a height, an id or an address
		if (/\d/.test(wanted) && wanted.length > 0) {
			const name = words.look(wanted.length > 20 ? `${query.trim().slice(0, 14)}…` : query.trim());
			fitting.push({ group: words.found, name, icon: 'search', act: look });
		}
		return fitting;
	});

	async function look() {
		const found = await find(query);
		if (!found) {
			missing = true;
			return;
		}
		onclose();
		await goto(found);
	}

	async function run({ act }: Entry) {
		if (act === look) return look();
		onclose();
		if (typeof act === 'string') await goto(act);
		else await act();
	}

	function move(event: KeyboardEvent) {
		const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
		if (step && entries.length > 0) {
			event.preventDefault();
			chosen = (chosen + step + entries.length) % entries.length;
			document.getElementById(`palette-${chosen}`)?.scrollIntoView({ block: 'nearest' });
		} else if (event.key === 'Enter' && entries[chosen]) {
			event.preventDefault();
			void run(entries[chosen]);
		}
	}
</script>

<dialog
	class="palette"
	aria-label={text.search}
	{onclose}
	onclick={(event) => event.target === event.currentTarget && onclose()}
	{@attach (dialog) => dialog.showModal()}
>
	<div class="box">
		<label>
			<Icon name="search" width={1.8} />
			<input
				role="combobox"
				aria-expanded="true"
				aria-controls="palette"
				aria-activedescendant={entries[chosen] ? `palette-${chosen}` : undefined}
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				placeholder={words.placeholder}
				bind:value={query}
				oninput={() => {
					chosen = 0;
					missing = false;
				}}
				onkeydown={move}
			/>
			<kbd>Esc</kbd>
		</label>
		<div id="palette" class="list" role="listbox" aria-label={text.search}>
			{#each entries as entry, i (`${entry.group} ${entry.name} ${entry.note ?? ''} ${i}`)}
				{#if entry.group !== entries[i - 1]?.group}<p role="presentation">{entry.group}</p>{/if}
				<div
					id="palette-{i}"
					role="option"
					tabindex="-1"
					aria-selected={i === chosen}
					onpointermove={() => (chosen = i)}
					onclick={() => run(entry)}
					onkeydown={move}
				>
					<Icon name={entry.icon} size={18} width={1.8} />
					<span class="name">{entry.name}</span>
					{#if entry.note}<span class="small muted">{entry.note}</span>{/if}
				</div>
			{/each}
		</div>
		{#if missing || entries.length === 0}<p class="muted none" role="status">{words.nothing}</p>{/if}
	</div>
</dialog>

<style>
	.palette {
		width: min(620px, calc(100vw - 32px));
		max-width: none;
		max-height: min(560px, 80dvh);
		margin: 96px auto auto;
		padding: 0;
		border: 1px solid var(--edge);
		border-radius: 16px;
		background: var(--panel);
		color: var(--text);
	}

	.palette::backdrop {
		background: var(--scrim);
	}

	.box {
		display: flex;
		flex-direction: column;
		max-height: inherit;
	}

	label {
		display: flex;
		align-items: center;
		gap: 14px;
		margin: 0 8px;
		padding: 16px;
		border-bottom: 1px solid var(--line);
		color: var(--muted);
	}

	input {
		flex: 1;
		min-width: 0;
		border: 0;
		outline: 0;
		background: none;
		color: var(--text);
		font-size: 17px;
	}

	kbd {
		padding: 3px 8px;
		border-radius: 6px;
		background: var(--cell);
		color: var(--text);
		font: 500 12px var(--mono);
	}

	.list {
		padding: 8px;
		overflow-y: auto;
	}

	.list > div {
		display: grid;
		grid-template-columns: 18px minmax(0, 1fr) auto;
		align-items: center;
		gap: 12px;
		min-height: 44px;
		padding: 0 14px;
		border-radius: 10px;
		cursor: pointer;
	}

	.list > p {
		padding: 8px 14px 4px;
		color: var(--muted);
		font-size: 13px;
	}

	.list :global(svg) {
		color: var(--muted);
	}

	[aria-selected='true'] {
		background: var(--cell);
	}

	.name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.none {
		padding: 4px 22px 18px;
	}
</style>
