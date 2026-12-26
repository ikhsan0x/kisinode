<script lang="ts">
	/** Head of a column. A click sorts the table by it, and another one turns it around. */
	interface Props {
		label: string;
		/** Missing if the table is sorted by another column. */
		order?: 'ascending' | 'descending';
		right?: boolean;
		onclick: () => void;
	}

	let { label, order, right = false, onclick }: Props = $props();
</script>

<th scope="col" class={{ right }} aria-sort={order ?? 'none'}>
	<button type="button" {onclick}>
		{label}<span aria-hidden="true">{order === 'ascending' ? '↑' : '↓'}</span>
	</button>
</th>

<style>
	button {
		position: relative;
		font-weight: inherit;
	}

	button:hover {
		color: var(--text);
	}

	/* Beside the word, so that columns keep their width */
	span {
		position: absolute;
		left: calc(100% + 4px);
		opacity: 0;
	}

	.right span {
		right: calc(100% + 4px);
		left: auto;
	}

	[aria-sort$='ending'] {
		color: var(--text) !important;
	}

	[aria-sort$='ending'] span {
		opacity: 1;
	}
</style>
