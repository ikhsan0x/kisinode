<script lang="ts">
	/** The own scheduled calls, and what can be done with them. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatUntil, parseAmount, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { hexOf } from '#lib/nameService.ts';
	import { SCHEDULER_ABI, leftOver, myJobs, schedulerCall, type Job } from '#lib/services.ts';
	import { KISI_SCHEDULER } from '#lib/system.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import { here } from '#lib/view.ts';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';

	const text = $derived(pick(texts).jobs);
	const jobs = latest(myJobs, { timed: false });
	const rest = latest(leftOver, { timed: false });

	/** What a dialog is about. */
	let asked = $state.raw<{ job?: Job; kind: 'add' | 'cancel' | 'claim' }>();
	let typed = $state('');
	let failure = $state('');
	let call = $state.raw<{ input: string; value: string }>();

	function close() {
		asked = call = undefined;
	}

	async function open(kind: 'add' | 'cancel' | 'claim', job?: Job) {
		typed = failure = '';
		call = undefined;
		asked = { kind, job };
		if (kind === 'cancel') call = { input: schedulerCall('cancel', [job!.id]), value: '0' };
		if (kind === 'claim') {
			const input = schedulerCall('claim', [await hexOf(app.address)]);
			call = { input, value: '0' };
		}
	}

	function add(event: SubmitEvent) {
		event.preventDefault();
		const value = parseAmount(typed);
		if (value === null) failure = t().errors.bad_amount;
		else call = { input: schedulerCall('topUp', [asked!.job!.id]), value };
	}

	const titleOf = (kind: string) =>
		kind === 'add' ? text.add : kind === 'cancel' ? text.cancel : text.claim;
</script>

<Panel title={text.title}>
	{#if rest.value && rest.value !== '0'}
		<p class="left">
			{text.left(formatAmount(rest.value))}
			<button class="button small fit" type="button" onclick={() => open('claim')}>{text.claim}</button>
		</p>
	{/if}
	{#if jobs.value?.length}
		<div class="scroller">
			<table class="table">
				<thead>
					<tr>
						<th scope="col">#</th>
						<th scope="col">{text.target}</th>
						<th scope="col">{text.next}</th>
						<th scope="col">{text.callsLeft}</th>
						<th scope="col" class="right">{text.deposit} (KISI)</th>
						<th scope="col" class="right">{text.state}</th>
					</tr>
				</thead>
				<tbody>
					{#each jobs.value as job (job.id)}
						<tr>
							<th scope="row">{job.id}</th>
							<td>
								<a class="mono" href="{here('/address')}?a={job.target}" title={job.target}>
									{shortAddress(job.target)}
								</a>
							</td>
							<td class="time">{formatUntil(job.nextTime, app.now)}</td>
							<td>{job.interval === 0 ? text.once : job.runs === 0 ? text.noEnd : job.runs}</td>
							<td class="right" title="{text.cost}: {job.cost}">{formatAmount(job.deposit)}</td>
							<td class="right actions">
								<span class={['tag', job.paused ? 'bad' : 'good']}>
									{job.paused ? text.paused : text.active}
								</span>
								<button class="link" type="button" onclick={() => open('add', job)}>{text.add}</button>
								<button class="link" type="button" onclick={() => open('cancel', job)}>{text.cancel}</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else if jobs.value}
		<p class="muted">{text.none}</p>
	{/if}
</Panel>

{#if asked && call}
	<Execute
		title={titleOf(asked.kind)}
		submit={t().send.confirm}
		to={KISI_SCHEDULER}
		value={call.value}
		input={call.input}
		abi={SCHEDULER_ABI}
		returns
		onclose={close}
	>
		{#if asked.job}
			<Group>
				<Fact label="#">{asked.job.id}</Fact>
				<div class="who">
					<span class="muted">{text.target}</span>
					<AddressText address={asked.job.target} />
				</div>
			</Group>
		{/if}
		{#if asked.kind === 'cancel'}<p class="small muted">{text.cancelNote}</p>{/if}
	</Execute>
{:else if asked?.kind === 'add'}
	<Dialog label={text.add} onclose={close}>
		<h2 class="title">{text.add}</h2>
		<form class="stack" onsubmit={add}>
			<div>
				<label class="label" for="top-up">{text.amount}</label>
				<input id="top-up" class="field" inputmode="decimal" autocomplete="off" required bind:value={typed} />
			</div>
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			<button class="button">{text.review}</button>
		</form>
	</Dialog>
{/if}

<style>
	.left {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 14px;
	}

	.actions {
		white-space: nowrap;
	}

	.actions button {
		display: block;
		min-height: 28px;
		margin-left: auto;
	}

	td a {
		white-space: nowrap;
	}

	.time {
		white-space: nowrap;
	}

	.who {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 10px 0;
	}

	h2 {
		font-size: 20px;
	}
</style>
