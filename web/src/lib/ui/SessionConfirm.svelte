<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatCost } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Key, Permissions } from '#lib/node/types.ts';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';
	import SessionFacts from './SessionFacts.svelte';
	import Unlock from './Unlock.svelte';

	/** What the user signs to start a session. */
	interface Props {
		permissions: Permissions;
		fee: string;
		onstarted: () => void;
	}

	let { permissions, fee, onstarted }: Props = $props();

	async function start(key: Key) {
		await app.call('openSession', key, permissions);
		onstarted();
	}
</script>

<Group>
	<SessionFacts {permissions} />
	<Fact label={t().send.fee}>{t().send.about(formatCost(fee))}</Fact>
</Group>
<Unlock submit={t().sessions.confirm} working={t().send.working} onunlock={start} />
