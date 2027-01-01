<script lang="ts">
	/** Asks for the amount if there is one, then shows what it costs before it is sent. */
	import { node } from './api.svelte';
	import Icon from './Icon.svelte';
	import { supported } from './passkey';
	import { formatAmount, parseAmount, plainAmount } from './format';
	import { settings, t } from './texts.svelte';
	import type { Action, State } from './types';

	interface Props {
		kind: Action['kind'];
		state: State;
		onclose: () => void;
	}

	let { kind, state: now, onclose }: Props = $props();

	/** Left in the wallet when somebody takes everything, for gas now and later. */
	const RESERVE = 10n ** 17n;
	/** See `MAX_COMMISSION` in core/src/staking. */
	const MOST_COMMISSION = 50;
	const locale = $derived(settings.language);
	const text = $derived(t().action[kind]);
	const days = $derived(Math.round(now.staking.unbondingSeconds / 86_400));
	const minStake = $derived(BigInt(now.staking.minStake));
	const extra = $derived(kind === 'register' ? BigInt(now.staking.registrationFee) : 0n);
	const own = $derived(BigInt(now.validator?.own ?? 0));
	const available = $derived.by(() => {
		if (kind === 'withdraw') return own;
		const rest = BigInt(now.wallet?.balance ?? 0) - extra - RESERVE;
		return rest > 0n ? rest : 0n;
	});
	const asks = $derived(kind === 'register' || kind === 'add' || kind === 'withdraw');

	let typed = $state('');
	let commission = $state(5);
	let action = $state.raw<Action>();
	let fee = $state<string>();
	let busy = $state(false);
	let problem = $state('');
	/** Only asked for once there is a passkey, because then the node insists on a proof. */
	const guarded = $derived((now.passkeys?.length ?? 0) > 0);
	let withCode = $state(!supported());
	let code = $state('');
	let dialog = $state<HTMLDialogElement>();

	const amount = $derived(parseAmount(typed));
	const wrong = $derived.by(() => {
		if (!typed.trim()) return '';
		if (amount === null || amount === 0n) return t().notAmount;
		if (amount > available) return t().tooMuch;
		if (kind === 'register' && amount < minStake) return t().tooLittle(formatAmount(minStake, locale));
		return '';
	});
	const warning = $derived(
		kind === 'withdraw' && amount !== null && !wrong && own - amount < minStake
			? t().belowMinimum(formatAmount(minStake, locale))
			: ''
	);
	const ready = $derived(!asks || (amount !== null && !wrong && Number.isInteger(commission) && commission >= 0 && commission <= MOST_COMMISSION));

	function wanted(): Action {
		const units = String(amount);
		if (kind === 'register') return { kind, amount: units, commission };
		if (kind === 'add') return { kind, amount: units };
		// Rewards arrive meanwhile, and nothing of them should stay behind
		if (kind === 'withdraw') return { kind, amount: amount === own ? null : units };
		return { kind };
	}

	async function run(work: () => Promise<void>) {
		busy = true;
		problem = '';
		try {
			await work();
		} catch (error) {
			problem = explain(error);
		}
		busy = false;
	}

	function explain(error: unknown): string {
		if (error instanceof DOMException) return t().finger.canceled;
		const message = error instanceof Error ? error.message : String(error);
		if (message === 'many') return t().login.many;
		if (message === 'fee') return t().dearer;
		if (message === 'confirm') return withCode ? t().login.wrong : t().finger.wrong;
		return `${t().refused} ${message}`;
	}

	const review = () =>
		run(async () => {
			const next = wanted();
			fee = kind === 'stop' || kind === 'start' ? undefined : await node.quote(next);
			action = next;
		});

	const send = () =>
		run(async () => {
			const wanted = action!;
			const proof = !guarded ? undefined : withCode ? { code } : await node.finger({ for: 'action', action: wanted });
			try {
				await node.act(wanted, proof, fee);
			} catch (error) {
				// Shows the new price, which has to be confirmed again
				if (error instanceof Error && error.message === 'fee') fee = await node.quote(wanted);
				throw error;
			}
			dialog?.close();
		});

	// Without an amount there is nothing to fill in, so the price is asked at once
	$effect(() => {
		dialog?.showModal();
		if (!asks) void review();
	});

	const exact = (units: bigint) => `${formatAmount(units, locale, 18)} KISI`;
	const pays = $derived(kind === 'register' || kind === 'add' ? (amount ?? 0n) : 0n);
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="title">
	<form
		onsubmit={(event) => {
			event.preventDefault();
			void (action ? send() : review());
		}}
	>
		<h2 id="title">{text.title}</h2>
		<p>{text.text(days)}</p>
		{#if asks && !action}
			<label for="amount">{t().amount}</label>
			<div class="amount">
				<input id="amount" class="field" inputmode="decimal" autocomplete="off" aria-describedby="hint" bind:value={typed} />
				<button type="button" class="button quiet" onclick={() => (typed = plainAmount(available, locale))}>{t().all}</button>
			</div>
			<p id="hint" class={['small', wrong ? 'bad' : 'muted']}>
				{wrong || t().available(formatAmount(available, locale))}
			</p>
			{#if warning}<p class="small bad">{warning}</p>{/if}
			{#if kind === 'register'}
				<label for="commission">{t().commission}</label>
				<input id="commission" class="field" type="number" min="0" max={MOST_COMMISSION} step="1" bind:value={commission} />
				<p class="muted small">{t().commissionNote}</p>
			{/if}
		{:else if action && fee !== undefined}
			<dl>
				{#if asks}
					<div><dt>{kind === 'withdraw' ? t().comesBack : t().stake.title}</dt><dd>{exact(amount ?? 0n)}</dd></div>
				{/if}
				{#if kind === 'register'}
					<div><dt>{t().stake.commission}</dt><dd>{commission}%</dd></div>
					<div><dt>{t().registrationFee}</dt><dd>{exact(extra)}</dd></div>
				{/if}
				<div><dt>{t().fee}</dt><dd>{exact(BigInt(fee))}</dd></div>
				{#if pays > 0n}
					<div class="total"><dt>{t().total}</dt><dd>{exact(pays + extra + BigInt(fee))}</dd></div>
				{/if}
			</dl>
			{#if kind === 'register'}<p class="small">{t().commissionNote}</p>{/if}
		{/if}
		{#if action && guarded}
			{#if withCode}
				<label for="proof">{t().login.code}</label>
				<input id="proof" class="field" type="password" autocomplete="current-password" bind:value={code} />
			{/if}
			{#if supported()}
				<button type="button" class="other" onclick={() => (withCode = !withCode)}>
					{withCode ? t().finger.useFinger : t().finger.useCode}
				</button>
			{/if}
		{/if}
		{#if problem}<p class="bad" role="alert">{problem}</p>{/if}
		<div class="buttons">
			<button type="button" class="button quiet" onclick={() => (asks && action ? (action = undefined) : dialog?.close())}>
				{asks && action ? t().back : t().cancel}
			</button>
			<button class="button" disabled={busy || !ready || (!asks && !action) || (!!action && guarded && withCode && !code.trim())}>
				{#if action && guarded && !withCode}<Icon name="fingerprint" />{/if}
				{action || !asks ? text.button : t().review}
			</button>
		</div>
	</form>
</dialog>

<style>
	dialog {
		width: calc(100% - 24px);
		max-width: 480px;
		max-height: calc(100dvh - 24px);
		padding: 24px;
		border: 1px solid var(--line);
		border-radius: 16px;
		background: var(--ground);
		color: var(--text);
	}

	dialog::backdrop {
		background: var(--scrim);
	}

	form {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	h2 {
		font-size: 22px;
	}

	label {
		margin-top: 8px;
		font-weight: 650;
	}

	.amount {
		display: flex;
		gap: 8px;
	}

	dl div {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 16px;
		padding: 8px 0;
	}

	dt {
		color: var(--muted);
	}

	dd {
		margin-left: auto;
		overflow-wrap: anywhere;
		text-align: right;
	}

	.total {
		border-top: 1px solid var(--line);
	}

	.total dd {
		font-weight: 700;
	}

	.other {
		align-self: flex-start;
		min-height: 44px;
		color: var(--accent);
		text-decoration: underline;
	}

	.buttons {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 10px;
		margin-top: 8px;
	}
</style>
