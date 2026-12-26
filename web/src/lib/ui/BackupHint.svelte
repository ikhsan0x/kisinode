<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import Icon from './Icon.svelte';
</script>

<!-- Only the passkey can open the wallet, and nobody has seen its words -->
{#if app.passkey?.holdsWallet && !settings.stored.wordsSeen}
	<a class="card" href={here('/settings/phrase')}>
		<Icon name="key" />
		<span>
			<b>{t().passkey.backupTitle}</b>
			<span class="small muted">{t().passkey.backupText}</span>
		</span>
		<Icon name="next" size={18} />
	</a>
{/if}

<style>
	a {
		display: flex;
		align-items: center;
		gap: 12px;
		color: var(--text);
		text-decoration: none;
	}

	a > span {
		flex: 1;
	}

	b {
		display: block;
		font-weight: 600;
	}
</style>
