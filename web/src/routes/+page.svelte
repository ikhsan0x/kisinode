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

<main>
	<img src={logo} alt="" width="120" height="120" />
	<h1>Kisinode</h1>
	<p lang="en">Post-quantum blockchain in your hand</p>
	<p>
		Proyek edukasi yang masih di tahap awal. Belum ada jaringan maupun koin. Yang bisa dicoba saat
		ini adalah pengukuran kecepatan tanda tangan post-quantum di perangkat Anda.
	</p>
	<p><a class="button" href={resolve('/bench')}>Ukur perangkat ini</a></p>
</main>
