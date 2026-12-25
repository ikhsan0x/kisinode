<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import {
		cleanAmount,
		formatAgo,
		formatAmount,
		formatClock,
		formatDuration,
		formatInteger,
		parseAmount,
		toUnits
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { Key } from '#lib/node/types.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Hexagon from '#lib/ui/Hexagon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import StakeDialog from '#lib/ui/StakeDialog.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import Unlock from '#lib/ui/Unlock.svelte';
	import { REGISTRATION_FEE, clockError, isRunning } from '#lib/validator.ts';

	/** A clock that is off by more than this comes too late for a vote now and then. */
	const MAX_CLOCK_ERROR = 2;

	const text = $derived(t().runValidator);
	const status = $derived(app.status);
	const own = $derived(status?.validator);
	const running = $derived(isRunning(own));
	const online = $derived(!!status?.peers && !status.syncing);
	const stakes = latest(() => app.call('stakes'), { timed: false });
	const validators = latest(() => app.call('validators'));
	const seen = $derived(validators.value?.find(({ address }) => address === app.address));
	/** The registration waits for a block. */
	const registering = $derived(
		app.history.some((tx) => tx.kind === 'register' && tx.height === null)
	);

	let typed = $state('');
	let commission = $state(5);
	const minStake = $derived(stakes.value?.minStake ?? '1000');
	const amount = $derived(typed === '' ? minStake : parseAmount(typed));
	const tooLittle = $derived(amount === null || toUnits(amount) < toUnits(minStake));
	const affordable = $derived(
		amount !== null &&
			toUnits(status?.available ?? '0') >= toUnits(amount) + toUnits(`${REGISTRATION_FEE}`)
	);

	let dialog = $state<'register' | 'start' | 'stop'>();
	const clock = clockError();

	/** A time that is near, such as "at 15:20, in 12 min". */
	function around(time: number): string {
		const left = time - app.now;
		return left > 30 ? text.at(formatClock(time), formatDuration(Math.max(60, left))) : text.nextBlock;
	}

	const headline = $derived.by(() => {
		if (!own) return '';
		if (own.banned) return text.banned;
		if (!running) {
			if (own.ended === 'safely') return text.safe;
			return own.state === 'missed' ? text.missed : text.off;
		}
		if (!online) return text.connecting;
		if (own.state === 'leaving') return text.leaving;
		if (own.state === 'votes') return text.votes;
		return text.waits;
	});
	const explanation = $derived.by(() => {
		if (!own) return '';
		if (own.banned) return text.bannedText;
		if (!running) {
			if (own.ended === 'other_device') return text.otherDevice;
			if (own.ended === 'storage') return text.storage;
			if (own.ended === 'safely') return text.safeText;
			if (own.state === 'missed') return text.missedText;
			return own.enough ? text.offText : text.notEnough(formatAmount(minStake));
		}
		if (!online) return text.connectingText;
		if (own.state === 'leaving') return text.leavingText(around(own.freeFrom ?? own.nextPeriod));
		if (own.state === 'votes') return text.votesText;
		if (own.elected) return text.takesOver(around(own.nextPeriod));
		return text.waitsText(around(own.nextPeriod));
	});

	async function start(key: Key) {
		await app.call('startValidator', key);
		dialog = undefined;
	}

	async function leave(leaving: boolean) {
		await app.call('leaveValidator', leaving);
		dialog = undefined;
	}

	async function stop() {
		await app.call('stopValidator');
		dialog = undefined;
	}
</script>

{#snippet clockNote()}
	{#await clock then error}
		{#if error !== null && Math.abs(error) > MAX_CLOCK_ERROR}
			<p class="error small" role="alert">{text.clock(formatInteger(Math.round(Math.abs(error))))}</p>
		{/if}
	{/await}
{/snippet}

<Page title={text.title} back={resolve('/app/validator')} tab="explore">
	<StakingSoon stakes={stakes.value} />
	{#if status?.staking && own}
		<section class="card stack" data-state={own.state} data-testid="validator">
			<div class="head" role="status">
				<Hexagon kind={own.state === 'votes' ? 'b' : own.ended === 'safely' ? 'm' : '-'} size={26} />
				<h2>{headline}</h2>
			</div>
			<p class="muted">{explanation}</p>
			{#if running && own.state !== 'leaving'}
				<button class="button quiet" type="button" onclick={() => (dialog = 'stop')}>
					{text.stop}
				</button>
			{:else if running}
				<div class="buttons">
					<button class="button quiet" type="button" onclick={() => leave(false)}>{text.stay}</button>
					<button class="button quiet" type="button" onclick={() => (dialog = 'stop')}>
						{text.stopNow}
					</button>
				</div>
			{:else if !own.banned}
				{@render clockNote()}
				<button
					class="button"
					type="button"
					disabled={!own.enough || !status.peers || app.storageFailed}
					onclick={() => (dialog = 'start')}
				>
					{status.peers ? text.start : text.connecting}
				</button>
			{/if}
		</section>
		<Group>
			<Fact label={text.stake}>{formatAmount(own.stake, 2)} KISI</Fact>
			<Fact label={t().validator.commission}>{own.commission}%</Fact>
			{#if stakes.value?.rewardsFrom}
				<Fact label={text.election}>{around(own.nextPeriod)}</Fact>
			{/if}
			{#if seen}
				<Fact label={t().validator.proposed}>{formatInteger(seen.blocks)}</Fact>
				{#if seen.lastSeen}
					<Fact label={t().validator.lastSeen}>
						<a href="{resolve('/app/block')}?n={seen.lastSeen[0]}">
							{formatInteger(seen.lastSeen[0])}
						</a>
						<span class="muted">{formatAgo(seen.lastSeen[1], app.now)}</span>
					</Fact>
				{/if}
			{/if}
		</Group>
		{#if running}<Note icon="lock">{text.keepOpen}</Note>{/if}
	{:else if status?.staking && registering}
		<section class="card stack">
			<h2>{text.registering}</h2>
			<p class="muted">{text.registeringText}</p>
		</section>
	{:else if status?.staking}
		<p class="muted">{text.intro}</p>
		<section class="card stack">
			<div>
				<label class="label" for="own-stake">{text.stake}</label>
				<input
					id="own-stake"
					class="field numeric"
					inputmode="decimal"
					autocomplete="off"
					placeholder={formatAmount(minStake)}
					value={typed}
					oninput={(event) => {
						typed = cleanAmount(event.currentTarget.value);
						event.currentTarget.value = typed;
					}}
				/>
				<p class={['small', 'numeric', tooLittle || !affordable ? 'error' : 'muted']} role="status">
					{#if tooLittle}
						{text.atLeast(formatAmount(minStake))}
					{:else if !affordable}
						{text.needsMore(
							formatAmount(minStake),
							formatInteger(REGISTRATION_FEE),
							formatAmount(status.available)
						)}
					{:else}
						{t().send.balance(formatAmount(status.available))}
					{/if}
				</p>
			</div>
			<div>
				<label class="label" for="commission">{t().validator.commission}: {commission}%</label>
				<input id="commission" type="range" min="0" max="50" bind:value={commission} />
				<p class="small muted">{text.commissionNote}</p>
			</div>
			<button
				class="button"
				type="button"
				disabled={tooLittle || !affordable || status.syncing}
				onclick={() => (dialog = 'register')}
			>
				{text.register}
			</button>
		</section>
	{/if}
	<section class="card stack">
		<h2>{t().validator.howTitle}</h2>
		<ul class="stack">
			{#each text.how as line (line)}<li>{line}</li>{/each}
		</ul>
	</section>
</Page>

{#if dialog === 'register' && amount !== null}
	<StakeDialog
		title={text.register}
		submit={text.registerNow}
		request={{ register: [commission, amount] }}
		onclose={() => (dialog = undefined)}
		onsent={() => (dialog = undefined)}
	>
		{#snippet facts()}
			<Fact label={text.stake}>{formatAmount(amount, 18)} KISI</Fact>
			<Fact label={t().validator.commission}>{commission}%</Fact>
			<Fact label={text.fee}>{REGISTRATION_FEE} KISI</Fact>
		{/snippet}
	</StakeDialog>
{:else if dialog === 'start'}
	<Dialog label={text.start} onclose={() => (dialog = undefined)}>
		<h2 class="title">{text.startTitle}</h2>
		<ul class="stack">
			{#each text.before as line (line)}<li>{line}</li>{/each}
		</ul>
		<Unlock submit={text.start} working={text.starting} onunlock={start} />
	</Dialog>
{:else if dialog === 'stop' && own}
	<Dialog label={text.stop} onclose={() => (dialog = undefined)}>
		<h2 class="title">{text.stopTitle}</h2>
		{#if own.state !== 'leaving'}
			<p>{text.stopText}</p>
			<button class="button" type="button" onclick={() => leave(true)}>{text.stopSafely}</button>
		{/if}
		<p class="small muted">{text.stopNowText}</p>
		<button class="button quiet" type="button" onclick={stop}>{text.stopNow}</button>
	</Dialog>
{/if}

<style>
	h2 {
		font-size: 16px;
		font-weight: 600;
	}

	h2.title {
		font-size: 20px;
	}

	.head {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}

	.buttons .button {
		flex: 1 1 140px;
	}

	input[type='range'] {
		display: block;
		width: 100%;
		height: 44px;
		accent-color: var(--mine);
	}

	ul {
		gap: 8px;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
