<script lang="ts">
	import { resolve } from '$app/paths';
	import logo from '#lib/assets/logo.svg';
</script>

<svelte:head>
	<title>Kisinode</title>
	<meta
		name="description"
		content="Blockchain post-quantum untuk edukasi, dengan node di browser dan ponsel."
	/>
</svelte:head>

<main class="prose">
	<img src={logo} alt="" width="120" height="120" />
	<h1>Kisinode</h1>
	<p lang="en">Post-quantum blockchain in your hand</p>
	<p>
		Blockchain untuk belajar. Browser Anda ikut menjadi node: ia memeriksa setiap blok sendiri dan
		meneruskannya ke browser lain. Koinnya hanya untuk uji coba dan tidak bernilai uang.
	</p>
	<p><a class="button" href={resolve('/app')}>Buka Kisinode</a></p>
	<p><a href={resolve('/bench')}>Ukur kecepatan perangkat ini</a></p>
</main>
