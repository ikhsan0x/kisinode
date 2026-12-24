<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { shortAddress } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import { settings, type Contact } from '#lib/settings.svelte.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	let query = $state('');
	let adding = $state(false);
	let name = $state('');
	let address = $state('');
	let failure = $state('');

	const contacts = $derived(settings.stored.contacts);
	const shown = $derived(
		contacts.filter(({ name, address }) =>
			`${name} ${address}`.toLowerCase().includes(query.trim().toLowerCase())
		)
	);

	async function add(event: SubmitEvent) {
		event.preventDefault();
		const contact = { name: name.trim(), address: address.trim().toLowerCase() };
		try {
			await app.call('checkAddress', contact.address);
		} catch (error) {
			failure = explain((error as Error).message);
			return;
		}
		if (contacts.some((c) => c.name === contact.name || c.address === contact.address)) {
			failure = t().contacts.exists;
			return;
		}
		const sorted = [...contacts, contact].sort((a, b) => a.name.localeCompare(b.name));
		settings.set({ contacts: sorted });
		name = address = failure = '';
		adding = false;
	}

	function remove(contact: Contact) {
		settings.set({ contacts: contacts.filter((other) => other.address !== contact.address) });
	}
</script>

{#snippet actions()}
	<button class="icon-button" type="button" aria-label={t().contacts.add} onclick={() => (adding = true)}>
		<Icon name="plus" size={22} />
	</button>
{/snippet}

<Page title={t().contacts.title} back={resolve('/app/setelan')} {actions}>
	{#if contacts.length > 0}
		<input
			class="field"
			type="search"
			aria-label={t().contacts.search}
			placeholder={t().contacts.search}
			bind:value={query}
		/>
		<Group>
			{#each shown as contact (contact.address)}
				<div class="contact">
					<a href="{resolve('/app/kirim')}?to={contact.address}">
						<span class="initial" aria-hidden="true">{[...contact.name][0].toUpperCase()}</span>
						<span class="name">{contact.name}</span>
						<span class="mono muted">{shortAddress(contact.address)}</span>
					</a>
					<button
						class="icon-button"
						type="button"
						aria-label="{t().contacts.remove}: {contact.name}"
						onclick={() => remove(contact)}><Icon name="trash" size={18} /></button
					>
				</div>
			{/each}
		</Group>
	{:else}
		<p class="muted">{t().contacts.empty}</p>
		<button class="button" type="button" onclick={() => (adding = true)}>{t().contacts.add}</button>
	{/if}
	<Note icon="lock">{t().contacts.note}</Note>
</Page>

{#if adding}
	<Dialog label={t().contacts.add} onclose={() => (adding = false)}>
		<h2 class="title">{t().contacts.add}</h2>
		<form class="stack" onsubmit={add}>
			<div>
				<label class="label" for="name">{t().contacts.name}</label>
				<input id="name" class="field" maxlength="40" required autocomplete="off" bind:value={name} />
			</div>
			<div>
				<label class="label" for="address">{t().contacts.address}</label>
				<input
					id="address"
					class="field"
					required
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					placeholder="kisi1…"
					bind:value={address}
				/>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			</div>
			<button class="button">{t().contacts.save}</button>
		</form>
	</Dialog>
{/if}

<style>
	.contact,
	.contact a {
		display: flex;
		align-items: center;
	}

	.contact a {
		flex: 1;
		gap: 12px;
		min-width: 0;
		min-height: 52px;
		color: var(--text);
		text-decoration: none;
	}

	.contact button {
		margin-right: -12px;
		color: var(--muted);
	}

	.initial {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: 9px;
		background: var(--cell);
		font-weight: 600;
	}

	.name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		font-weight: 500;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
