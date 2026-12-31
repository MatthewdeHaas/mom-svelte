<script lang="ts">
	import type { ActionData } from './$types';
	import { enhance } from '$app/forms';

	const { form }: { form: ActionData } = $props();
</script>

<div class="page">
	<header class="page-header">
		<h1>Account</h1>
		<p>Change the password you use to sign in.</p>
	</header>

	<form class="card" method="POST" action="?/changePassword" use:enhance>
		<label>
			Current password
			<input type="password" name="currentPassword" autocomplete="current-password" required />
		</label>
		<label>
			New password
			<input
				type="password"
				name="newPassword"
				autocomplete="new-password"
				minlength="10"
				required
			/>
			<span class="hint">At least 10 characters.</span>
		</label>
		<label>
			Confirm new password
			<input
				type="password"
				name="confirmPassword"
				autocomplete="new-password"
				minlength="10"
				required
			/>
		</label>
		<button type="submit">Change password</button>
	</form>

	{#if form?.action === 'changePassword' && form.success}
		<p class="notice ok">
			Password changed.
			{#if form.otherSessionsRevoked}
				You are signed out on your other devices.
			{:else}
				Could not sign out your other devices; do it from another device if needed.
			{/if}
		</p>
	{:else if form?.action === 'changePassword' && form.error}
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
	.card {
		display: flex;
		flex-direction: column;
		gap: 14px;
		max-width: 360px;
		padding: 20px;
		border: 1px solid var(--motm-border, #e4e4e7);
		border-radius: 8px;
		background: white;
	}
	label {
		display: flex;
		flex-direction: column;
		gap: 4px;
		font-size: 13px;
		color: var(--motm-text);
	}
	input {
		padding: 7px 10px;
		border: 1px solid var(--motm-border, #d4d4d8);
		border-radius: 6px;
	}
	.hint {
		font-size: 12px;
		color: var(--motm-text-muted);
	}
	button {
		align-self: flex-start;
		padding: 7px 14px;
		border: 1px solid var(--motm-border, #d4d4d8);
		border-radius: 6px;
		background: #18181b;
		color: white;
		font-size: 13px;
		cursor: pointer;
	}
	.notice {
		max-width: 360px;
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
