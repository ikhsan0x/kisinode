<script lang="ts">
	/** What a name cannot promise. */
	import { t } from '#lib/i18n/index.svelte.ts';
	import Note from './Note.svelte';
</script>

<Note>{t().names.noProof}</Note>
<Note>{t().names.noTakeBack}</Note>
