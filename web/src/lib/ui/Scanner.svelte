<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/i18n/index.svelte.ts';

	// Not in the TypeScript library yet
	interface BarcodeDetector {
		detect(source: HTMLVideoElement): Promise<{ rawValue: string }[]>;
	}
	type Detectors = { BarcodeDetector: new (options: { formats: string[] }) => BarcodeDetector };

	const SCAN_EVERY_MS = 200;

	let { onscan }: { onscan: (text: string) => void } = $props();

	let video: HTMLVideoElement;
	let denied = $state(false);

	onMount(() => {
		let stream: MediaStream | undefined;
		let timer: ReturnType<typeof setTimeout>;
		let closed = false;
		const detector = new (window as unknown as Detectors).BarcodeDetector({ formats: ['qr_code'] });

		const look = async () => {
			// Fails until the first picture has arrived
			const codes = await detector.detect(video).catch(() => []);
			if (closed) return;
			if (codes.length > 0) onscan(codes[0].rawValue);
			else timer = setTimeout(look, SCAN_EVERY_MS);
		};
		const open = async () => {
			try {
				stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment' } });
				if (closed) return stream.getTracks().forEach((track) => track.stop());
				video.srcObject = stream;
				await video.play();
				void look();
			} catch {
				denied = !closed;
			}
		};
		void open();
		return () => {
			closed = true;
			clearTimeout(timer);
			stream?.getTracks().forEach((track) => track.stop());
		};
	});
</script>

<p class="muted" role="status">{denied ? t().scan.denied : t().scan.text}</p>
<!-- svelte-ignore a11y_media_has_caption -->
<video bind:this={video} playsinline muted hidden={denied}></video>

<style>
	video {
		width: 100%;
		aspect-ratio: 1;
		border-radius: 12px;
		background: #000;
		object-fit: cover;
	}
</style>
