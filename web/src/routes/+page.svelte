<script lang="ts">
	import { resolve } from '$app/paths';
	import logo from '#lib/assets/logo.svg';
</script>

<svelte:head>
	<title>Kisinode</title>
	<meta
		name="description"
		content="Post-quantum blockchain for education, with nodes in browsers and phones."
	/>
</svelte:head>

<main class="prose">
	<img src={logo} alt="" width="120" height="120" />
	<h1>Kisinode</h1>
	<p>Post-quantum blockchain in your hand</p>
	<p>
		A blockchain for learning. Your browser becomes a node: it checks every block itself and passes
		it on to other browsers. The coins are only for testing and have no value.
	</p>
	<p><a class="button" href={resolve('/app')}>Open Kisinode</a></p>
	<p><a href={resolve('/bench')}>Measure this device</a></p>
</main>
