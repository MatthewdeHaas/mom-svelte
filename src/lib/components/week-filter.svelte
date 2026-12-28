<script lang="ts">
  import { Calendar } from '$lib/components/ui/calendar/index.js';
  import * as Popover from '$lib/components/ui/popover/index.js';
  import { parseDate } from '@internationalized/date';
  import type { DateValue } from '@internationalized/date';
  import { weekBoundsEST, shiftDate, formatWeekDisplay, todayEST } from '$lib/utils/dates';

  /**
   * Calendar-week picker for a date-range filter. Picking any day selects the
   * Monday–Sunday week (EST) that contains it. The ‹ › buttons move one week.
   *
   * `from` and `to` are YYYY-MM-DD strings, or '' when no week is set. The
   * parent owns the values and reacts to `onPick` / `onClear`.
   */
  let {
    from = '',
    to = '',
    onPick,
    onClear,
  }: {
    from?: string;
    to?: string;
    onPick: (from: string, to: string) => void;
    onClear: () => void;
  } = $props();

  let open = $state(false);

  // Anchor for the calendar: the selected week's Monday, or today.
  const anchor = $derived(from || todayEST());

  const label = $derived(
    from && to ? `Week of ${formatWeekDisplay(from, to)}` : 'Pick a week',
  );

  function pickDay(val: DateValue | undefined) {
    if (!val) return;
    const b = weekBoundsEST(val.toString());
    open = false;
    onPick(b.from, b.to);
  }

  function step(days: number) {
    const b = weekBoundsEST(shiftDate(anchor, days));
    onPick(b.from, b.to);
  }
</script>

<div class="week-filter">
  <button type="button" class="nav" onclick={() => step(-7)} aria-label="Previous week">‹</button>

  <Popover.Root bind:open>
    <Popover.Trigger class="week-label-btn">
      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <rect x="3" y="4" width="18" height="18" rx="2" ry="2" />
        <line x1="16" y1="2" x2="16" y2="6" />
        <line x1="8" y1="2" x2="8" y2="6" />
        <line x1="3" y1="10" x2="21" y2="10" />
      </svg>
      {label}
    </Popover.Trigger>
    <Popover.Content class="motm-cal" align="center" sideOffset={6}>
      <Calendar type="single" value={parseDate(anchor)} onValueChange={(val) => pickDay(val)} />
    </Popover.Content>
  </Popover.Root>

  <button type="button" class="nav" onclick={() => step(7)} aria-label="Next week">›</button>

  {#if from || to}
    <button type="button" class="clear" onclick={onClear}>Clear</button>
  {/if}
</div>

<style>
  .week-filter {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .nav {
    width: 28px;
    height: 28px;
    border: 1px solid var(--motm-border);
    border-radius: 6px;
    background: #fff;
    color: var(--motm-text-muted);
    font-size: 14px;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .nav:hover { border-color: var(--motm-pink); color: var(--motm-text); }
  .clear {
    background: none;
    border: none;
    color: var(--motm-text-muted);
    font-size: 12px;
    cursor: pointer;
    text-decoration: underline;
    padding: 0 4px;
  }

  /* Portaled popover content: must be global to reach the calendar. */
  :global(.week-label-btn) {
    flex: 1;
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
    width: 100%;
  }
  :global(.week-label-btn:hover) { border-color: var(--motm-pink); }
  :global(.week-label-btn svg) { flex-shrink: 0; color: var(--motm-text-muted); }
  :global(.motm-cal [data-selected] > *) {
    background-color: var(--motm-pink) !important;
    color: #fff !important;
  }
  :global(.motm-cal [data-today]:not([data-selected]) > *) {
    background-color: var(--motm-pink-light) !important;
    color: var(--motm-pink-dark) !important;
  }
</style>
