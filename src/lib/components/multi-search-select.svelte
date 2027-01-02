<script lang="ts">
	import { fuzzyFilter } from '$lib/utils/fuzzy';

	/**
	 * Multi-select built on the same search input and menu as SearchSelect.
	 * Clicking an option toggles it, and the menu stays open while you pick.
	 * Chosen options appear as removable chips, and each id posts through a
	 * hidden input named `name`. With `bulk`, "Select all" and "Clear" act on
	 * every option, not only the ones the search shows.
	 */
	let {
		options,
		value = $bindable([]),
		name,
		placeholder = 'Search…',
		emptyLabel = 'No matches',
		hasError = false,
		bulk = false,
		limit = 200
	}: {
		options: { id: string; name: string }[];
		value?: string[];
		name: string;
		placeholder?: string;
		emptyLabel?: string;
		hasError?: boolean;
		bulk?: boolean;
		limit?: number;
	} = $props();

	const listId = `msel-list-${Math.random().toString(36).slice(2, 8)}`;

	let query = $state('');
	let open = $state(false);
	let active = $state(0);

	const matches = $derived(fuzzyFilter(options, query, (o) => o.name, limit));
	const chosen = $derived(options.filter((o) => value.includes(o.id)));

	function toggle(id: string) {
		value = value.includes(id) ? value.filter((v) => v !== id) : [...value, id];
	}

	function selectAll() {
		value = options.map((o) => o.id);
	}

	function clearAll() {
		value = [];
	}

	function onInput(e: Event) {
		query = (e.target as HTMLInputElement).value;
		open = true;
		active = 0;
	}

	function onFocus() {
		query = '';
		open = true;
		active = 0;
	}

	function onBlur() {
		open = false;
		query = '';
	}

	function onKeydown(e: KeyboardEvent) {
		if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
			open = true;
			return;
		}
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			active = Math.min(active + 1, matches.length - 1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			active = Math.max(active - 1, 0);
		} else if (e.key === 'Enter' && open && matches[active]) {
			e.preventDefault();
			toggle(matches[active].id);
		} else if (e.key === 'Escape') {
			open = false;
			query = '';
		}
	}
</script>

<div class="msel" class:error={hasError}>
	{#if bulk}
		<div class="bulk">
			<button type="button" class="bulk-btn" disabled={options.length === 0} onclick={selectAll}>
				Select all
			</button>
			{#if value.length > 0}
				<button type="button" class="bulk-btn" onclick={clearAll}>Clear</button>
			{/if}
			<span class="count">{value.length} of {options.length} selected</span>
		</div>
	{/if}

	<div class="picker">
		<input
			type="text"
			role="combobox"
			aria-controls={listId}
			aria-expanded={open}
			aria-autocomplete="list"
			autocomplete="off"
			{placeholder}
			aria-label={placeholder}
			value={open ? query : ''}
			oninput={onInput}
			onfocus={onFocus}
			onblur={onBlur}
			onkeydown={onKeydown}
		/>

		{#if open}
			<ul id={listId} class="menu" role="listbox" aria-multiselectable="true">
				{#each matches as opt, i (opt.id)}
					{@const on = value.includes(opt.id)}
					<li
						role="option"
						aria-selected={on}
						class:active={i === active}
						class:on
						onmousedown={(e) => {
							e.preventDefault();
							toggle(opt.id);
						}}
						onmouseenter={() => (active = i)}
					>
						<span class="tick" aria-hidden="true">{on ? '✓' : ''}</span>
						{opt.name}
					</li>
				{:else}
					<li class="empty">{emptyLabel} “{query}”</li>
				{/each}
			</ul>
		{/if}
	</div>

	{#if chosen.length > 0}
		<ul class="chips">
			{#each chosen as opt (opt.id)}
				<li class="chip">
					{opt.name}
					<button
						type="button"
						class="chip-x"
						aria-label="Remove {opt.name}"
						onclick={() => toggle(opt.id)}
					>
						×
					</button>
				</li>
			{/each}
		</ul>
	{/if}

	{#each value as id (id)}
		<input type="hidden" {name} value={id} />
	{/each}
</div>

<style>
	.msel {
		display: flex;
		flex-direction: column;
		gap: 8px;
		min-width: 0;
	}
	.bulk {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	.bulk-btn {
		padding: 4px 10px;
		border: 1px solid var(--motm-border);
		border-radius: 6px;
		background: #fff;
		color: var(--motm-pink-dark);
		font-size: 12.5px;
		font-weight: 600;
		font-family: inherit;
		cursor: pointer;
	}
	.bulk-btn:hover:not(:disabled) {
		border-color: var(--motm-pink);
	}
	.bulk-btn:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.count {
		margin-left: auto;
		font-size: 12px;
		color: var(--motm-text-muted);
	}

	.picker {
		position: relative;
		min-width: 0;
	}
	.picker input[type='text'] {
		width: 100%;
		box-sizing: border-box;
		min-height: 44px;
		padding: 10px 12px;
		border: 1px solid var(--motm-border);
		border-radius: 7px;
		font-size: 15px;
		font-family: inherit;
		color: var(--motm-text);
		background: #fff;
		outline: none;
		transition: border-color 120ms;
	}
	.picker input[type='text']:focus {
		border-color: var(--motm-pink);
	}
	.msel.error .picker input[type='text'] {
		border-color: #e24b4a;
	}

	.menu {
		position: absolute;
		z-index: 20;
		top: calc(100% + 4px);
		left: 0;
		right: 0;
		max-height: 280px;
		overflow-y: auto;
		margin: 0;
		padding: 4px;
		list-style: none;
		background: #fff;
		border: 1px solid var(--motm-border);
		border-radius: 8px;
		box-shadow: 0 6px 18px rgba(0, 0, 0, 0.08);
	}
	.menu li {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 9px 10px;
		border-radius: 6px;
		font-size: 14px;
		color: var(--motm-text);
		cursor: pointer;
	}
	.menu li.active {
		background: var(--motm-pink-light);
		color: var(--motm-pink-dark);
	}
	.menu li.on {
		font-weight: 600;
	}
	.tick {
		width: 14px;
		flex-shrink: 0;
		color: var(--motm-pink-dark);
		font-weight: 700;
	}
	.menu li.empty {
		color: var(--motm-text-muted);
		cursor: default;
	}
	.menu li.empty:hover {
		background: none;
	}

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 5px 6px 5px 12px;
		border-radius: 999px;
		background: var(--motm-pink-light);
		color: var(--motm-pink-dark);
		font-size: 13px;
		font-weight: 500;
	}
	.chip-x {
		width: 20px;
		height: 20px;
		border: none;
		border-radius: 50%;
		background: transparent;
		color: inherit;
		font-size: 15px;
		line-height: 1;
		cursor: pointer;
	}
	.chip-x:hover {
		background: rgba(0, 0, 0, 0.06);
	}
</style>
