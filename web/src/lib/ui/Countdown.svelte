<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	/** Encoded size of a transfer, rounded up. Tells how many fit into a block. */
	const TRANSFER_BYTES = 2_600;
	/** Seconds that a new block needs to be made, checked and sent around. */
	const TRAVEL = 1;
	const RADIUS = 26;
	const LENGTH = 2 * Math.PI * RADIUS;

	const status = $derived(app.status);
	/** When the transaction started to wait, as far as this page knows. */
	const since = Date.now() / 1000;
	/** Finer than `app.now`, so that the number changes at the right moment. */
	let now = $state(since);

	$effect(() => {
		const timer = setInterval(() => (now = Date.now() / 1000), 200);
		return () => clearInterval(timer);
	});

	/** Whole blocks of other transactions that may come first. */
	const ahead = $derived(
		status ? Math.floor((Math.max(1, status.waiting) - 1) / (status.maxBlockLen / TRANSFER_BYTES)) : 0
	);
	/** Seconds until a block arrives that can contain the transaction. */
	const next = $derived.by(() => {
		if (!status) return 0;
		const { startTime, slotSeconds } = status;
		// Blocks are made at the beginning of a slot
		const slot = Math.floor((since - startTime) / slotSeconds) + 1;
		const arrival = startTime + slot * slotSeconds + TRAVEL;
		const missed = Math.max(0, Math.ceil((now - arrival) / slotSeconds));
		return arrival + missed * slotSeconds - now;
	});
	const left = $derived(next + ahead * (status?.slotSeconds ?? 0));
	const share = $derived(status ? next / (status.slotSeconds + TRAVEL) : 0);
</script>

{#if status?.peers}
	<div class="countdown">
		<svg width="64" height="64" viewBox="0 0 64 64" aria-hidden="true">
			<circle cx="32" cy="32" r={RADIUS} />
			<circle
				class="left"
				cx="32"
				cy="32"
				r={RADIUS}
				stroke-dasharray={LENGTH}
				stroke-dashoffset={LENGTH * (1 - share)}
			/>
		</svg>
		<strong class="numeric" role="timer" data-testid="countdown">{Math.ceil(left)}</strong>
		<p>
			{t().transaction.countdown}
			<span class="small muted">
				{ahead > 0 ? t().transaction.queue(ahead) : t().transaction.countdownNote}
			</span>
		</p>
	</div>
{:else}
	<p class="muted">{t().send.offline}</p>
{/if}

<style>
	.countdown {
		position: relative;
		display: flex;
		align-items: center;
		gap: 14px;
	}

	svg {
		flex: none;
		rotate: -90deg;
	}

	circle {
		fill: none;
		stroke: var(--cell);
		stroke-width: 5;
	}

	.left {
		stroke: var(--mine);
		stroke-linecap: round;
	}

	strong {
		position: absolute;
		width: 64px;
		font-size: 24px;
		text-align: center;
	}

	p {
		font-weight: 600;
	}

	p span {
		display: block;
		font-weight: 400;
	}
</style>
