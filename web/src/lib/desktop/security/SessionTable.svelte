<script lang="ts">
	import { nameFunction } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatInteger, formatUntil } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { SessionView } from '#lib/node/types.ts';
	import { KEYS, sessionName } from '#lib/sessions.svelte.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import TokenLimit from '#lib/ui/TokenLimit.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/security.ts';

	interface Props {
		sessions: SessionView[];
		onend: (session: SessionView) => void;
	}

	let { sessions, onend }: Props = $props();
	const text = $derived(pick(texts));
</script>

<div class="scroller">
	<table class="table">
		<thead>
			<tr>
				<th scope="col">{text.session}</th>
				<th scope="col">{text.mayDo}</th>
				<th scope="col" class="right">{text.left}</th>
				<th scope="col" class="right">{text.keys}</th>
				<th scope="col">{text.ends}</th>
				<th scope="col"><span class="hidden">{text.end}</span></th>
			</tr>
		</thead>
		<tbody>
			{#each sessions as session (session.number)}
				<tr>
					<th scope="row">{sessionName(session)}</th>
					<td>
						<!-- Nothing that it may do can be left out -->
						{#if session.payments}<p>{text.payments}</p>{/if}
						{#each session.targets as target, i (i)}
							<p>
								<AddressLink address={target.contract} />
								{#each target.functions as name (name)}
									<span class="mono">
										{#await nameFunction(target.contract, name)}0x{name}{:then known}{known}{/await}
									</span>
								{/each}
							</p>
							<TokenLimit targets={session.targets} index={i} />
						{/each}
					</td>
					<td class="right">{formatAmount(session.limit)} KISI</td>
					<td class="right">{t().sessions.usedOf(formatInteger(session.nextKey), formatInteger(KEYS))}</td>
					<td>{formatUntil(session.expires, app.now)}</td>
					<td class="right">
						<button class="button danger fit small" type="button" onclick={() => onend(session)}>
							{text.end}
						</button>
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	table {
		min-width: 620px;
	}

	td p {
		overflow-wrap: anywhere;
	}

	.mono {
		margin-left: 6px;
	}

	.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
