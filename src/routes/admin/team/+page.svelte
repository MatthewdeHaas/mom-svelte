<script lang="ts">
	import type { PageData, ActionData } from './$types';
	import { enhance } from '$app/forms';

	const { data, form }: { data: PageData; form: ActionData } = $props();

	let newEmail = $state('');
	let confirmId = $state<string | null>(null);

	function fmt(iso: string): string {
		return new Date(iso).toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric' });
	}
</script>

<div class="page">
	<header class="page-header">
		<h1>Team</h1>
		<p>Admins can manage recipes, orders and exports. New admins sign in with an emailed link.</p>
	</header>

	<form class="add-form" method="POST" action="?/add" use:enhance>
		<input
			type="email"
			name="email"
			placeholder="name@example.com"
			bind:value={newEmail}
			required
			aria-label="Email address"
		/>
		<button type="submit" disabled={!newEmail.trim()}>Add admin</button>
	</form>

	{#if form?.action === 'add' && form.success}
		<p class="notice ok">
			{form.created ? 'Added' : 'Promoted'} {form.email}.
			{#if form.emailSent}
				A sign-in link was sent.
			{:else}
				The sign-in email could not be sent ({form.emailError}). They can request a link from the login page once email is configured.
			{/if}
		</p>
	{:else if form?.action === 'add' && form.error}
		<p class="notice err">{form.error}</p>
	{/if}

	<table>
		<thead>
			<tr>
				<th>Email</th>
				<th>Name</th>
				<th>Admin since</th>
				<th class="actions-col"></th>
			</tr>
		</thead>
		<tbody>
			{#each data.admins as admin (admin.id)}
				{@const isMe = admin.id === data.meId}
				<tr>
					<td>{admin.email}{#if isMe} <span class="you">(you)</span>{/if}</td>
					<td>{admin.name}</td>
					<td>{fmt(admin.createdAt)}</td>
					<td class="actions-col">
						{#if isMe}
							<button type="button" disabled title="You cannot remove your own admin access">Remove</button>
						{:else if confirmId === admin.id}
							<form method="POST" action="?/remove" use:enhance={() => async ({ update }) => { confirmId = null; await update(); }}>
								<input type="hidden" name="id" value={admin.id} />
								<button type="submit" class="danger">Confirm remove</button>
								<button type="button" onclick={() => (confirmId = null)}>Cancel</button>
							</form>
						{:else}
							<button type="button" onclick={() => (confirmId = admin.id)}>Remove</button>
						{/if}
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
	{#if form?.action === 'remove' && form.error}
		<p class="notice err">{form.error}</p>
	{/if}
</div>

<style>
	.page-header {
		margin-bottom: 24px;
	}
	.page-header h1 {
		font-size: 22px;
		font-weight: 600;
		color: var(--motm-text);
		letter-spacing: -0.02em;
	}
	.page-header p {
		font-size: 13.5px;
		color: var(--motm-text-muted);
		margin-top: 3px;
	}
	.add-form {
		display: flex;
		gap: 8px;
		margin-bottom: 16px;
	}
	.add-form input {
		flex: 1;
		max-width: 320px;
		padding: 7px 10px;
		border: 1px solid var(--motm-border, #d4d4d8);
		border-radius: 6px;
	}
	button {
		padding: 6px 12px;
		border: 1px solid var(--motm-border, #d4d4d8);
		border-radius: 6px;
		background: white;
		font-size: 13px;
		cursor: pointer;
	}
	button:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}
	button.danger {
		color: #b91c1c;
		border-color: #fca5a5;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 13.5px;
	}
	th,
	td {
		text-align: left;
		padding: 8px 10px;
		border-bottom: 1px solid var(--motm-border, #e4e4e7);
	}
	th {
		font-weight: 600;
		color: var(--motm-text-muted);
	}
	.actions-col {
		text-align: right;
		width: 1%;
		white-space: nowrap;
	}
	.actions-col form {
		display: inline-flex;
		gap: 6px;
	}
	.you {
		color: var(--motm-text-muted);
		font-size: 12px;
	}
	.notice {
		margin: 12px 0;
		padding: 8px 12px;
		border-radius: 6px;
		font-size: 13px;
	}
	.notice.ok {
		background: #ecfdf5;
		color: #065f46;
	}
	.notice.err {
		background: #fef2f2;
		color: #991b1b;
	}
</style>
