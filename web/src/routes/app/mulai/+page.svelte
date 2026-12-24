<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import logo from '#lib/assets/logo.svg';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import { passkeysSupported, usePasskey } from '#lib/passkey.ts';
	import { hexagon } from '#lib/ui/hexagon.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import NewPassword from '#lib/ui/NewPassword.svelte';
	import Note from '#lib/ui/Note.svelte';
	import PasskeySetup from '#lib/ui/PasskeySetup.svelte';
	import WordList from '#lib/ui/WordList.svelte';

	const QUESTIONS = 3;
	const OPTIONS = 6;

	let step = $state<'start' | 'words' | 'check' | 'password'>('start');
	/** Only in the memory of this page until the password is chosen. */
	let words = $state<string[]>([]);
	let questions = $state<{ position: number; options: string[] }[]>([]);
	let answered = $state(0);
	let wrong = $state('');
	let passkeys = $state(false);
	let failure = $state('');

	void passkeysSupported().then((supported) => (passkeys = supported));

	const number = $derived({ start: 0, words: 1, check: 2, password: 3 }[step]);
	const question = $derived(questions[answered]);

	/** Random order. The quiz decides nothing, so this need not be unpredictable. */
	const shuffled = <T,>(items: T[]) =>
		items
			.map((item) => ({ item, key: Math.random() }))
			.sort((a, b) => a.key - b.key)
			.map(({ item }) => item);

	async function signIn() {
		failure = '';
		try {
			await app.createWithPasskey(await usePasskey());
		} catch (error) {
			failure = explain((error as Error).message);
		}
	}

	async function create() {
		words = (await app.call('newPhrase')).split(' ');
		step = 'words';
	}

	function startCheck() {
		const positions = shuffled(words.map((_, i) => i)).slice(0, QUESTIONS);
		questions = positions.map((position) => {
			const others = [...new Set(words)].filter((word) => word !== words[position]);
			return { position, options: shuffled([words[position], ...shuffled(others).slice(0, OPTIONS - 1)]) };
		});
		answered = 0;
		wrong = '';
		step = 'check';
	}

	function answer(word: string) {
		if (word !== words[question.position]) {
			wrong = word;
			return;
		}
		wrong = '';
		if (answered + 1 === QUESTIONS) step = 'password';
		else answered += 1;
	}

	function back() {
		step = step === 'password' ? 'check' : step === 'check' ? 'words' : 'start';
		if (step === 'check') startCheck();
	}

	// Background of the start screen: 11 by 11 cells, with a gap for the logo
	const CELL = 36;
	const RADIUS = CELL / Math.sqrt(3);
	const HIGHLIGHTS: Record<string, string> = {
		'1,3': 'b', '2,1': 'b', '4,9': 'b', '8,5': 'b', '8,8': 'm', '9,2': 'b', '2,7': 'b', '7,9': 'b'
	};
	const cells = Array.from({ length: 121 }, (_, i) => {
		const [row, column] = [Math.floor(i / 11), i % 11];
		const x = CELL * (column + 0.5 + (row % 2) / 2);
		const y = RADIUS + 1.5 * RADIUS * row;
		const hidden = Math.hypot(x - 207, y - 177) < 84;
		return { path: hexagon(x, y, RADIUS - 2), kind: HIGHLIGHTS[`${row},${column}`] ?? '-', hidden };
	}).filter((cell) => !cell.hidden);
</script>

<svelte:head><title>{t().create.title} · Kisinode</title></svelte:head>

{#if step === 'start'}
	<main class="start">
		<div class="art">
			<svg viewBox="0 0 414 354" aria-hidden="true">
				{#each cells as { path, kind }, i (i)}<path d={path} data-kind={kind} />{/each}
			</svg>
			<img src={logo} alt="Kisinode" width="138" height="138" />
		</div>
		<div class="text">
			<h1 class="title">{t().start.headline}</h1>
			<p>{t().start.text}</p>
		</div>
		<div class="buttons">
			{#if passkeys}
				<PasskeySetup
					kind="wallet"
					submit={t().passkey.create}
					oncreated={(passkey) => app.createWithPasskey(passkey)}
				/>
				<button class="button quiet" type="button" onclick={signIn}>{t().passkey.signIn}</button>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
				<p class="small muted">{t().passkey.about}</p>
				<div class="words">
					<button type="button" onclick={create}>{t().start.createWithWords}</button>
					<a href={resolve('/app/pulihkan')}>{t().start.restore}</a>
				</div>
			{:else}
				<button class="button" type="button" onclick={create}>{t().start.create}</button>
				<a class="button quiet" href={resolve('/app/pulihkan')}>{t().start.restore}</a>
			{/if}
			<p class="small muted">{t().start.warning}</p>
		</div>
	</main>
{:else}
	<main class="steps">
		<header>
			<button class="icon-button" type="button" aria-label={t().common.back} onclick={back}>
				<Icon name="back" size={22} />
			</button>
			<span>{t().create.title}</span>
		</header>
		<div class="progress" role="img" aria-label={t().create.step(number)}>
			{#each { length: 3 }, i (i)}<span class={{ done: i < number }}></span>{/each}
		</div>

		{#if step === 'words'}
			<h1 class="title">{t().create.wordsTitle}</h1>
			<WordList {words} />
			<Note icon="lock">{t().create.wordsNote}</Note>
			<button class="button bottom" type="button" onclick={startCheck}>{t().create.written}</button>
		{:else if step === 'check'}
			<h1 class="title">{t().create.checkTitle(question.position + 1)}</h1>
			<p class="muted">{t().create.checkText(answered + 1)}</p>
			<div class="options">
				{#each question.options as word (word)}
					<button type="button" class={{ wrong: word === wrong }} onclick={() => answer(word)}>
						{word}
					</button>
				{/each}
			</div>
			<p class="error" role="status">{wrong && t().create.checkWrong(wrong)}</p>
			<button class="button quiet bottom" type="button" onclick={back}>{t().create.showAgain}</button>
		{:else}
			<h1 class="title">{t().create.passwordTitle}</h1>
			<p class="muted">{t().create.passwordText}</p>
			<NewPassword
				submit={t().common.done}
				onsubmit={(password) => app.createWallet(words.join(' '), password)}
			/>
		{/if}
	</main>
{/if}

<style>
	main {
		display: flex;
		flex-direction: column;
		max-width: 480px;
		min-height: 100dvh;
		margin: 0 auto;
		padding: 0 16px calc(20px + env(safe-area-inset-bottom));
	}

	.start {
		gap: 24px;
	}

	.art {
		position: relative;
		margin: 0 -28px;
		padding-top: 24px;
		overflow: hidden;
	}

	.art svg {
		display: block;
		width: 100%;
	}

	.art path {
		fill: var(--cell);
	}

	.art [data-kind='b'] {
		fill: var(--block);
	}

	.art [data-kind='m'] {
		fill: var(--mine);
	}

	.art img {
		position: absolute;
		top: calc(50% + 12px);
		left: 50%;
		translate: -50% -50%;
	}

	.text {
		display: flex;
		flex-direction: column;
		gap: 8px;
		font-size: 17px;
	}

	.text h1 {
		font-size: 32px;
	}

	.buttons {
		display: flex;
		flex-direction: column;
		gap: 10px;
		margin-top: auto;
		text-align: center;
	}

	.words {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 0 20px;
	}

	.words > * {
		display: flex;
		align-items: center;
		min-height: 44px;
		color: var(--accent);
		font-weight: 500;
		text-decoration: none;
	}

	.steps {
		gap: 14px;
	}

	header {
		display: flex;
		align-items: center;
		min-height: 52px;
		margin: 0 0 -10px -12px;
		font-size: 18px;
		font-weight: 600;
	}

	.progress {
		display: flex;
		gap: 6px;
	}

	.progress span {
		flex: 1;
		height: 4px;
		border-radius: 2px;
		background: var(--line);
	}

	.progress .done {
		background: var(--block);
	}

	.options {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 8px;
	}

	.options button {
		min-height: 56px;
		border: 1px solid var(--edge);
		border-radius: 12px;
		background: var(--panel);
		font-size: 18px;
		font-weight: 500;
	}

	.options .wrong {
		border-color: var(--red);
	}

	.bottom {
		margin-top: auto;
	}
</style>
