<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';

	// 5xx never shows the underlying message. 4xx shows what the server said,
	// e.g. "recipe … has no ingredients", so the operator knows what to fix.
	const isServerError = $derived(page.status >= 500);
	const message = $derived(
		isServerError ? 'internal server error' : (page.error?.message ?? 'Something went wrong.')
	);
</script>

<svelte:head>
	<title>{page.status} · Meals on the Move</title>
</svelte:head>

<main class="error-page">
	<p class="status">{page.status}</p>
	<h1>{message}</h1>
	<a href={resolve('/')}>Back to home</a>
</main>

<style>
	.error-page {
		min-height: 60vh;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 0.75rem;
		padding: 2rem;
		text-align: center;
	}
	.status {
		font-size: 0.875rem;
		letter-spacing: 0.1em;
		color: #6b7280;
	}
	h1 {
		font-size: 1.5rem;
		font-weight: 600;
		max-width: 40rem;
	}
	a {
		color: #be185d;
		text-decoration: underline;
	}
</style>
