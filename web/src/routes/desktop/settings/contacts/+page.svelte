<script lang="ts">
	import { findContacts, removeContact } from '#lib/contacts.ts';
	import Panel from '#lib/desktop/Panel.svelte';
	import WalletTabs from '#lib/desktop/WalletTabs.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/wallet.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import ContactForm from '#lib/ui/ContactForm.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';

	const text = $derived(pick(texts));
	let query = $state('');
	const contacts = $derived(settings.stored.contacts);
	const shown = $derived(findContacts(query));
</script>

<Page title={text.title} wide>
	<WalletTabs />
	<div class="columns">
		<Panel title={t().contacts.title}>
			{#if contacts.length > 0}
				<input
					class="field"
					type="search"
					aria-label={t().contacts.search}
					placeholder={t().contacts.search}
					bind:value={query}
				/>
				{#if shown.length > 0}
					<div class="scroller">
						<table class="table">
							<thead>
								<tr>
									<th scope="col">{t().contacts.name}</th>
									<th scope="col">{t().contacts.address}</th>
									<th scope="col"></th>
								</tr>
							</thead>
							<tbody>
								{#each shown as contact (contact.address)}
									<tr>
										<th scope="row">{contact.name}</th>
										<td>
											<CopyButton text={contact.address} label={shortAddress(contact.address)} />
										</td>
										<td class="right">
											<span class="actions">
												<a
													class="button quiet fit small"
													href="{here('/send')}?to={contact.address}"
													aria-label={text.contacts.send(contact.name)}>{t().home.send}</a
												>
												<button
													class="icon-button"
													type="button"
													title={t().contacts.remove}
													aria-label="{t().contacts.remove}: {contact.name}"
													onclick={() => removeContact(contact)}
													><Icon name="trash" size={18} width={1.8} /></button
												>
											</span>
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{:else}
					<p class="muted" role="status">{text.table.none}</p>
				{/if}
			{:else}
				<p class="muted">{t().contacts.empty}</p>
			{/if}
		</Panel>
		<Panel title={t().contacts.add}>
			<div class="stack">
				<ContactForm />
				<Note icon="lock">{t().contacts.note}</Note>
			</div>
		</Panel>
	</div>
</Page>

<style>
	.columns {
		--columns: minmax(0, 2.05fr) minmax(300px, 1fr);
		align-items: start;
	}

	.field {
		margin-bottom: 18px;
	}

	.table :is(th, td) {
		padding-block: 6px;
	}

	th[scope='row'] {
		overflow-wrap: anywhere;
	}

	.actions {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 6px;
	}

	.actions a {
		text-decoration: none;
	}

	.icon-button {
		width: 40px;
		height: 40px;
		margin-right: -10px;
		color: var(--muted);
	}

	.icon-button:hover {
		color: var(--text);
	}

	.stack {
		gap: 18px;
	}
</style>
