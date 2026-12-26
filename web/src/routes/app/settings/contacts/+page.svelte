<script lang="ts">
	import { findContacts, removeContact } from '#lib/contacts.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import ContactForm from '#lib/ui/ContactForm.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	let query = $state('');
	let adding = $state(false);

	const contacts = $derived(settings.stored.contacts);
	const shown = $derived(findContacts(query));
</script>

{#snippet actions()}
	<button class="icon-button" type="button" aria-label={t().contacts.add} onclick={() => (adding = true)}>
		<Icon name="plus" size={22} />
	</button>
{/snippet}

<Page title={t().contacts.title} back={here('/settings')} {actions}>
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
					<a href="{here('/send')}?to={contact.address}">
						<span class="initial" aria-hidden="true">{[...contact.name][0].toUpperCase()}</span>
						<span class="name">{contact.name}</span>
						<span class="mono muted">{shortAddress(contact.address)}</span>
					</a>
					<button
						class="icon-button"
						type="button"
						aria-label="{t().contacts.remove}: {contact.name}"
						onclick={() => removeContact(contact)}><Icon name="trash" size={18} /></button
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
		<ContactForm onadded={() => (adding = false)} />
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
