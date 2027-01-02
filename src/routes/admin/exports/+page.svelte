<script lang="ts">
	import { fade } from 'svelte/transition';
	let { data } = $props();
	import DateSelector, { type SelectorTab } from '$lib/components/date-selector.svelte';
	import { todayEST, weekBoundsEST, formatDateDisplay, formatWeekDisplay } from '$lib/utils/dates';

	const EXPORTS = [
		{
			id: 'productionOrder',
			endpoint: 'production-order',
			title: 'Production order',
			description:
				'Per-recipe production quantities broken down by meal category. Used by the kitchen team.',
			format: 'Excel (.xlsx)',
			icon: 'utensils',
			dateLabel: 'Shipment date'
		},
		{
			id: 'shoppingList',
			endpoint: 'shopping-list',
			title: 'Shopping list',
			description: 'Consolidated ingredient quantities across all orders. Used for purchasing.',
			format: 'Excel (.xlsx)',
			icon: 'cart',
			dateLabel: 'Shipment date'
		},
		{
			id: 'packingSlips',
			endpoint: 'packing-slips',
			title: 'Packing slips',
			description:
				'Per-company packing slips for the selected week, ready for printing and dispatch.',
			format: 'PDF',
			icon: 'document',
			dateLabel: 'Any date in the week'
		}
	] as const;

	type PreviewData =
		| { recipes: number; totalMeals: number }
		| { ingredients: number; orders: number }
		| { slips: number; companies: number };

	type CardState =
		| { phase: 'idle' }
		| { phase: 'loading' }
		| { phase: 'preview'; data: PreviewData }
		| { phase: 'error'; message: string };

	const EXPORT_TABS: SelectorTab[] = ['week', 'day'];
	const initialWeek = weekBoundsEST(todayEST());

	// Per card: the selected tab and the from/to range the DateSelector writes.
	let tabs = $state<SelectorTab[]>(EXPORTS.map(() => 'week'));
	let froms = $state<string[]>(EXPORTS.map(() => initialWeek.from));
	let tos = $state<string[]>(EXPORTS.map(() => initialWeek.to));
	let states = $state<CardState[]>(EXPORTS.map(() => ({ phase: 'idle' })));

	function buildUrl(i: number, path: string): string {
		const base = `/admin/exports/${path}`;
		if (tabs[i] === 'week') return `${base}?week_of=${froms[i]}`;
		// Day mode: xlsx exports take a range (single-day); packing-slips takes a reference date.
		if (path === 'packing-slips') return `${base}?date=${froms[i]}`;
		return `${base}?from=${froms[i]}&to=${tos[i]}`;
	}

	async function fetchPreview(i: number, endpoint: string) {
		states[i] = { phase: 'loading' };
		try {
			const res = await fetch(buildUrl(i, `${endpoint}/preview`));
			if (!res.ok) throw new Error(await res.text());
			states[i] = { phase: 'preview', data: await res.json() };
		} catch {
			states[i] = { phase: 'error', message: 'Could not load preview. Try again.' };
		}
	}

	function reset(i: number) {
		states[i] = { phase: 'idle' };
	}

	function previewLines(endpoint: string, data: PreviewData): string[] {
		if (endpoint === 'production-order' && 'recipes' in data)
			return [`${data.recipes} recipes`, `${data.totalMeals} total meals`];
		if (endpoint === 'shopping-list' && 'ingredients' in data)
			return [`${data.ingredients} ingredients`, `across ${data.orders} orders`];
		if (endpoint === 'packing-slips' && 'slips' in data)
			return [`${data.slips} packing slips`, `for ${data.companies} companies`];
		return [];
	}
</script>

<div class="page-header">
	<h1 class="page-title">Exports</h1>
	<p class="page-sub">Download production and logistics documents</p>
</div>

{#if data.exportError}
	<div class="error-box" transition:fade={{ duration: 150 }}>{data.exportError}</div>
{/if}

<div class="export-grid">
	{#each EXPORTS as exp, i (exp.endpoint)}
		{@const state = states[i]}
		<div class="export-card">
			<div class="export-card-body">
				<div class="export-icon">
					{#if exp.icon === 'cart'}
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
							<path d="M6 2 3 6v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6l-3-4z" />
							<line x1="3" y1="6" x2="21" y2="6" />
							<path d="M16 10a4 4 0 0 1-8 0" />
						</svg>
					{:else if exp.icon === 'utensils'}
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
							<path d="M3 2v7c0 1.1.9 2 2 2h4a2 2 0 0 0 2-2V2" />
							<path d="M7 2v20" />
							<path d="M21 15V2a5 5 0 0 0-5 5v6c0 1.1.9 2 2 2h3zm0 0v7" />
						</svg>
					{:else}
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
							<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
							<polyline points="14 2 14 8 20 8" />
							<line x1="16" y1="13" x2="8" y2="13" />
							<line x1="16" y1="17" x2="8" y2="17" />
							<polyline points="10 9 9 9 8 9" />
						</svg>
					{/if}
				</div>

				<p class="export-title">{exp.title}</p>
				<p class="export-desc">{exp.description}</p>

				<span class="export-format">
					{#if exp.format.includes('xlsx')}
						<svg
							width="11"
							height="11"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2.5"
						>
							<polyline points="8 17 12 21 16 17" />
							<line x1="12" y1="12" x2="12" y2="21" />
							<path d="M20.88 18.09A5 5 0 0 0 18 9h-1.26A8 8 0 1 0 3 16.29" />
						</svg>
					{:else}
						<svg
							width="11"
							height="11"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2.5"
						>
							<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
							<polyline points="14 2 14 8 20 8" />
						</svg>
					{/if}
					{exp.format}
				</span>
			</div>

			<div class="export-card-footer">
				<DateSelector
					bind:from={froms[i]}
					bind:to={tos[i]}
					bind:tab={tabs[i]}
					tabs={EXPORT_TABS}
					onChange={() => reset(i)}
				/>

				<!-- Preview result -->
				{#if state.phase === 'preview'}
					<div class="preview-box" transition:fade={{ duration: 150 }}>
						<p class="preview-label">
							{tabs[i] === 'week'
								? `Week of ${formatWeekDisplay(froms[i], tos[i])}`
								: formatDateDisplay(froms[i])}
						</p>
						{#each previewLines(exp.endpoint, state.data) as line, i (i)}
							<span class="preview-line">{line}</span>
						{/each}
						{#if previewLines(exp.endpoint, state.data).length === 0}
							<span class="preview-empty">No orders found.</span>
						{/if}
					</div>
					<button class="reset-btn" onclick={() => reset(i)}>← Change selection</button>
				{/if}

				{#if state.phase === 'error'}
					<div class="error-box" transition:fade={{ duration: 150 }}>
						{state.message}
					</div>
				{/if}

				<!-- Action buttons -->
				<div class="btn-row">
					{#if state.phase !== 'preview'}
						<button
							class="preview-btn"
							disabled={state.phase === 'loading'}
							onclick={() => fetchPreview(i, exp.endpoint)}
						>
							{state.phase === 'loading' ? 'Checking…' : 'Preview'}
						</button>
					{/if}

					<!-- eslint-disable svelte/no-navigation-without-resolve -->
					<a
						href={state.phase === 'preview' ? buildUrl(i, exp.endpoint) : undefined}
						class="download-btn"
						class:disabled={state.phase !== 'preview'}
						data-sveltekit-reload
					>
						<svg
							width="14"
							height="14"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2.5"
						>
							<polyline points="8 17 12 21 16 17" />
							<line x1="12" y1="12" x2="12" y2="21" />
							<path d="M20.88 18.09A5 5 0 0 0 18 9h-1.26A8 8 0 1 0 3 16.29" />
						</svg>
						Download
					</a>
					<!-- eslint-enable svelte/no-navigation-without-resolve -->
				</div>
			</div>
		</div>
	{/each}
</div>

<style>
	.page-header {
		margin-bottom: 28px;
	}
	.page-title {
		font-size: 22px;
		font-weight: 600;
		color: var(--motm-text);
		letter-spacing: -0.02em;
	}
	.page-sub {
		font-size: 13.5px;
		color: var(--motm-text-muted);
		margin-top: 3px;
	}

	.export-grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
		gap: 16px;
	}

	.export-card {
		background: #fff;
		border: 1px solid var(--motm-border);
		border-radius: 10px;
		overflow: hidden;
		display: flex;
		flex-direction: column;
	}

	.export-card-body {
		padding: 22px 22px 18px;
		flex: 1;
	}

	.export-icon {
		width: 38px;
		height: 38px;
		border-radius: 9px;
		background: var(--motm-pink-light);
		display: flex;
		align-items: center;
		justify-content: center;
		margin-bottom: 14px;
	}
	.export-icon svg {
		width: 18px;
		height: 18px;
		color: var(--motm-pink-dark);
	}

	.export-title {
		font-size: 15px;
		font-weight: 600;
		color: var(--motm-text);
		margin-bottom: 6px;
	}
	.export-desc {
		font-size: 13px;
		color: var(--motm-text-muted);
		line-height: 1.55;
		margin-bottom: 14px;
	}
	.export-format {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		font-size: 11.5px;
		font-weight: 600;
		padding: 2px 8px;
		border-radius: 4px;
		background: #f3f3f1;
		color: #666;
	}

	.export-card-footer {
		padding: 14px 22px;
		border-top: 1px solid var(--motm-border);
		background: #faf8f6;
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.preview-box {
		background: #f0f7ff;
		border: 1px solid #c7deff;
		border-radius: 8px;
		padding: 12px 14px;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.preview-label {
		font-size: 11px;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: #3b6fc4;
		margin-bottom: 4px;
	}
	.preview-line {
		font-size: 13px;
		color: var(--motm-text);
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.preview-line::before {
		content: '';
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: #3b6fc4;
		flex-shrink: 0;
	}
	.preview-empty {
		font-size: 13px;
		color: var(--motm-text-muted);
		font-style: italic;
	}

	.error-box {
		background: #fef2f2;
		border: 1px solid #fecaca;
		border-radius: 8px;
		padding: 10px 14px;
		font-size: 13px;
		color: #b91c1c;
	}

	.reset-btn {
		background: none;
		border: none;
		font-size: 11.5px;
		color: var(--motm-text-muted);
		cursor: pointer;
		text-decoration: underline;
		padding: 0;
		font-family: inherit;
	}
	.reset-btn:hover {
		color: var(--motm-text);
	}

	.btn-row {
		display: flex;
		gap: 8px;
	}

	.preview-btn {
		flex: 1;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		padding: 9px 16px;
		border-radius: 8px;
		font-size: 13.5px;
		font-weight: 500;
		font-family: inherit;
		background: #fff;
		color: var(--motm-text);
		border: 1.5px solid var(--motm-border);
		cursor: pointer;
		transition: border-color 120ms;
	}
	.preview-btn:hover:not(:disabled) {
		border-color: var(--motm-pink);
	}
	.preview-btn:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.download-btn {
		flex: 1;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 7px;
		padding: 9px 16px;
		border-radius: 8px;
		font-size: 13.5px;
		font-weight: 500;
		font-family: inherit;
		background: var(--motm-pink);
		color: #fff;
		border: none;
		cursor: pointer;
		text-decoration: none;
		transition: background 120ms;
	}
	.download-btn:hover {
		background: var(--motm-pink-dark);
	}
	.download-btn.disabled {
		opacity: 0.5;
		pointer-events: none;
	}
</style>
