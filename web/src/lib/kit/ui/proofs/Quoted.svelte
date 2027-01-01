<script lang="ts">
	/** Text that a stranger has written. In a box of its own, so that its line breaks and
	 * marks cannot look like parts of the page. */
	let { text }: { text: string } = $props();
</script>

<div class="quoted" dir="auto">{text}</div>

<style>
	.quoted {
		overflow: auto;
		max-height: 40dvh;
		padding: 8px 12px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--ground);
		line-height: 1.5;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		unicode-bidi: isolate;
	}
</style>
