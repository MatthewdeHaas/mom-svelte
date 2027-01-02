<script lang="ts" module>
	/**
	 * `day`: one date. `week`: the Monday–Sunday (EST) week containing the
	 * anchor. `custom`: two native inputs for an arbitrary range.
	 */
	export type SelectorTab = 'day' | 'week' | 'custom';

	/** Single-date fields (forms): only the day tab, no tab row. */
	export const SINGLE_TABS: SelectorTab[] = ['day'];
	/** Range filters: day, week or a custom from/to pair. */
	export const RANGE_TABS: SelectorTab[] = ['day', 'week', 'custom'];
</script>

<script lang="ts">
	import { Calendar } from '$lib/components/ui/calendar/index.js';
	import * as Popover from '$lib/components/ui/popover/index.js';
	import { parseDate } from '@internationalized/date';
	import type { DateValue } from '@internationalized/date';
	import {
		formatDateDisplay,
		formatWeekDisplay,
		shiftDate,
		todayEST,
		weekBoundsEST
	} from '$lib/utils/dates';

	/**
	 * The one date selector for the admin app. `from` and `to` are YYYY-MM-DD
	 * strings, or '' when nothing is set. For single-date fields bind only
	 * `from`; `to` is kept equal to it. Shortcuts: Today, and This week when
	 * the week tab is enabled. Stepping ‹ › moves one day or one week,
	 * depending on the active tab.
	 *
	 * `tab` is optional and bindable. When unset, the tab is inferred from the
	 * values. Pass `name` / `toName` to submit the values from a form.
	 */
	let {
		from = $bindable(''),
		to = $bindable(''),
		tab = $bindable(undefined),
		tabs = SINGLE_TABS,
		clearable = false,
		disabled = false,
		hasError = false,
		id,
		name,
		toName,
		onChange
	}: {
		from?: string;
		to?: string;
		tab?: SelectorTab;
		tabs?: SelectorTab[];
		clearable?: boolean;
		disabled?: boolean;
		hasError?: boolean;
		id?: string;
		name?: string;
		toName?: string;
		onChange?: (from: string, to: string) => void;
	} = $props();

	const TAB_LABELS: Record<SelectorTab, string> = { day: 'Day', week: 'Week', custom: 'Custom' };

	let open = $state(false);

	function inferTab(f: string, t: string): SelectorTab {
		if (!f) return tabs.includes('week') ? 'week' : tabs[0];
		if (!t || f === t) return 'day';
		const b = weekBoundsEST(f);
		return b.from === f && b.to === t ? 'week' : 'custom';
	}

	const activeTab: SelectorTab = $derived(tab ?? inferTab(from, to));
	const thisWeekFrom = $derived(weekBoundsEST(todayEST()).from);

	const todayActive = $derived(activeTab === 'day' && from === todayEST());
	const thisWeekActive = $derived(activeTab === 'week' && from === thisWeekFrom);

	const label = $derived.by(() => {
		if (activeTab === 'week') {
			if (!from) return 'Pick a week';
			const suffix = from === thisWeekFrom ? ' · this week' : '';
			return formatWeekDisplay(from, to) + suffix;
		}
		if (!from) return 'Pick a date';
		const suffix = from === todayEST() ? ' · today' : '';
		return formatDateDisplay(from) + suffix;
	});

	function emit(f: string, t: string) {
		from = f;
		to = t;
		onChange?.(f, t);
	}

	function pickDay(d: string) {
		tab = 'day';
		emit(d, d);
	}

	function pickWeek(anyDay: string) {
		tab = 'week';
		const b = weekBoundsEST(anyDay);
		emit(b.from, b.to);
	}

	function selectTab(t: SelectorTab) {
		if (t === 'custom') {
			tab = 'custom';
			return;
		}
		const base = from || todayEST();
		if (t === 'day') pickDay(base);
		else pickWeek(base);
	}

	function step(dir: -1 | 1) {
		const base = from || todayEST();
		if (activeTab === 'week') {
			const b = weekBoundsEST(shiftDate(base, 7 * dir));
			emit(b.from, b.to);
		} else {
			const d = shiftDate(base, dir);
			emit(d, d);
		}
	}

	function onCalendar(val: DateValue | undefined) {
		if (!val) return;
		open = false;
		if (activeTab === 'week') pickWeek(val.toString());
		else pickDay(val.toString());
	}

	function clear() {
		emit('', '');
	}
</script>

<div class="ds" class:error={hasError}>
	{#if tabs.length > 1}
		<div class="ds-tabs" role="group" aria-label="Date selection mode">
			{#each tabs as t (t)}
				<button
					type="button"
					class="ds-tab"
					class:active={activeTab === t}
					aria-pressed={activeTab === t}
					{disabled}
					onclick={() => selectTab(t)}
				>
					{TAB_LABELS[t]}
				</button>
			{/each}
		</div>
	{/if}

	{#if activeTab === 'custom'}
		<div class="ds-custom">
			<label class="ds-field">
				<span>From</span>
				<input type="date" bind:value={from} {disabled} onchange={() => onChange?.(from, to)} />
			</label>
			<label class="ds-field">
				<span>To</span>
				<input type="date" bind:value={to} {disabled} onchange={() => onChange?.(from, to)} />
			</label>
		</div>
	{:else}
		<div class="ds-nav">
			<button
				type="button"
				class="ds-step"
				aria-label={activeTab === 'week' ? 'Previous week' : 'Previous day'}
				{disabled}
				onclick={() => step(-1)}
			>
				‹
			</button>

			<Popover.Root bind:open>
				<Popover.Trigger class="ds-trigger" {id} {disabled}>
					<svg
						width="12"
						height="12"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
					>
						<rect x="3" y="4" width="18" height="18" rx="2" ry="2" />
						<line x1="16" y1="2" x2="16" y2="6" />
						<line x1="8" y1="2" x2="8" y2="6" />
						<line x1="3" y1="10" x2="21" y2="10" />
					</svg>
					{label}
				</Popover.Trigger>
				<Popover.Content class="motm-cal" align="center" sideOffset={6}>
					<Calendar
						type="single"
						value={parseDate(from || todayEST())}
						onValueChange={(val) => onCalendar(val)}
					/>
				</Popover.Content>
			</Popover.Root>

			<button
				type="button"
				class="ds-step"
				aria-label={activeTab === 'week' ? 'Next week' : 'Next day'}
				{disabled}
				onclick={() => step(1)}
			>
				›
			</button>
		</div>
	{/if}

	<div class="ds-shortcuts">
		<button
			type="button"
			class="ds-shortcut"
			class:active={todayActive}
			{disabled}
			onclick={() => pickDay(todayEST())}
		>
			Today
		</button>
		{#if tabs.includes('week')}
			<button
				type="button"
				class="ds-shortcut"
				class:active={thisWeekActive}
				{disabled}
				onclick={() => pickWeek(todayEST())}
			>
				This week
			</button>
		{/if}
		{#if clearable && (from || to)}
			<button type="button" class="ds-clear" {disabled} onclick={clear}>Clear</button>
		{/if}
	</div>

	{#if name}<input type="hidden" {name} value={from} {disabled} />{/if}
	{#if toName}<input type="hidden" name={toName} value={to} {disabled} />{/if}
</div>

<style>
	.ds {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}
	.ds.error :global(.ds-trigger) {
		border-color: #e24b4a;
	}

	/* Mode tabs (Day / Week / Custom) */
	.ds-tabs {
		display: flex;
		gap: 4px;
		background: #efefed;
		border-radius: 7px;
		padding: 3px;
	}
	.ds-tab {
		flex: 1;
		padding: 5px 0;
		border: none;
		border-radius: 5px;
		font-size: 12.5px;
		font-weight: 500;
		font-family: inherit;
		background: transparent;
		color: var(--motm-text-muted);
		cursor: pointer;
		transition:
			background 100ms,
			color 100ms;
	}
	.ds-tab.active {
		background: #fff;
		color: var(--motm-text);
		box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
	}

	/* ‹ trigger › row */
	.ds-nav {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
	}
	.ds-step {
		width: 28px;
		height: 28px;
		flex-shrink: 0;
		border: 1px solid var(--motm-border);
		border-radius: 6px;
		background: #fff;
		color: var(--motm-text-muted);
		font-size: 14px;
		cursor: pointer;
		display: flex;
		align-items: center;
		justify-content: center;
		transition: border-color 120ms;
	}
	.ds-step:hover:not(:disabled) {
		border-color: var(--motm-pink);
		color: var(--motm-text);
	}

	/* Today / This week / Clear */
	.ds-shortcuts {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.ds-shortcut {
		flex: 1;
		padding: 5px 8px;
		border: 1.5px solid var(--motm-border);
		border-radius: 6px;
		font-size: 11.5px;
		font-weight: 600;
		font-family: inherit;
		background: #fff;
		color: var(--motm-text-muted);
		cursor: pointer;
		transition:
			border-color 120ms,
			color 120ms;
		text-align: center;
	}
	.ds-shortcut:hover:not(:disabled) {
		border-color: var(--motm-pink);
		color: var(--motm-text);
	}
	.ds-shortcut.active {
		border-color: var(--motm-pink);
		color: var(--motm-pink-dark);
		background: var(--motm-pink-light);
	}
	.ds-clear {
		background: none;
		border: none;
		color: var(--motm-text-muted);
		font-size: 12px;
		cursor: pointer;
		text-decoration: underline;
		padding: 0 4px;
	}

	/* Custom range inputs */
	.ds-custom {
		display: flex;
		gap: 8px;
	}
	.ds-field {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 3px;
		font-size: 11.5px;
		font-weight: 500;
		color: var(--motm-text-muted);
	}
	.ds-field input {
		border: 1px solid var(--motm-border);
		border-radius: 6px;
		padding: 5px 8px;
		font-size: 13px;
		color: var(--motm-text);
		background: var(--motm-surface);
		font-family: inherit;
		min-width: 0;
	}

	/* Portaled trigger/popover: must be global to reach the calendar. */
	:global(.ds-trigger) {
		flex: 1;
		min-width: 0;
		text-align: center;
		font-size: 12.5px;
		font-weight: 500;
		color: var(--motm-text);
		line-height: 1.35;
		padding: 4px 6px;
		background: #fff;
		border: 1px solid var(--motm-border);
		border-radius: 6px;
		min-height: 28px;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 5px;
		cursor: pointer;
		font-family: inherit;
		transition: border-color 120ms;
		width: 100%;
	}
	:global(.ds-trigger:hover:not(:disabled)) {
		border-color: var(--motm-pink);
	}
	:global(.ds-trigger:disabled) {
		cursor: default;
		opacity: 0.6;
	}
	:global(.ds-trigger svg) {
		flex-shrink: 0;
		color: var(--motm-text-muted);
	}

	/* Tint the selected day and today indicator to motm pink */
	:global(.motm-cal [data-selected] > *) {
		background-color: var(--motm-pink) !important;
		color: #fff !important;
	}
	:global(.motm-cal [data-today]:not([data-selected]) > *) {
		background-color: var(--motm-pink-light) !important;
		color: var(--motm-pink-dark) !important;
	}
</style>
