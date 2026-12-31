<script lang="ts">
  import { Calendar } from '$lib/components/ui/calendar/index.js';
  import * as Popover from '$lib/components/ui/popover/index.js';
  import { parseDate } from '@internationalized/date';
  import type { DateValue } from '@internationalized/date';
  import { formatDateDisplay, shiftDate, todayEST } from '$lib/utils/dates';

  /**
   * Single-day picker, styled like the export page: ‹ and › step one day,
   * and the centre button opens the shared shadcn calendar. `value` is a
   * YYYY-MM-DD string, or '' when nothing is picked yet.
   */
  let {
    value = $bindable(''),
    name,
    id,
    hasError = false,
  }: {
    value?: string;
    name: string;
    id?: string;
    hasError?: boolean;
  } = $props();

  let open = $state(false);

  const label = $derived(value ? formatDateDisplay(value) : 'Pick a date');

  function pick(val: DateValue | undefined) {
    if (!val) return;
    value = val.toString();
    open = false;
  }

  function step(days: number) {
    value = shiftDate(value || todayEST(), days);
  }
</script>

<div class="dp" class:error={hasError}>
  <button type="button" class="nav" onclick={() => step(-1)} aria-label="Previous day">‹</button>

  <Popover.Root bind:open>
    <Popover.Trigger class="dp-label" {id}>
      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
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
        value={parseDate(value || todayEST())}
        onValueChange={(val) => pick(val)}
      />
    </Popover.Content>
  </Popover.Root>

  <button type="button" class="nav" onclick={() => step(1)} aria-label="Next day">›</button>

  <input type="hidden" {name} {value} />
</div>

<style>
  .dp {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .dp.error :global(.dp-label) { border-color: #E24B4A; }

  .nav {
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border: 1px solid var(--motm-border);
    border-radius: 6px;
    background: #fff;
    color: var(--motm-text-muted);
    font-size: 15px;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .nav:hover { border-color: var(--motm-pink); color: var(--motm-text); }

  /* Portaled trigger/popover: must be global to match the export page. */
  :global(.dp-label) {
    flex: 1;
    min-width: 0;
    text-align: center;
    font-size: 13px;
    font-weight: 500;
    color: var(--motm-text);
    padding: 6px 10px;
    background: #fff;
    border: 1px solid var(--motm-border);
    border-radius: 7px;
    min-height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    cursor: pointer;
    font-family: inherit;
  }
  :global(.dp-label:hover) { border-color: var(--motm-pink); }
  :global(.dp-label svg) { flex-shrink: 0; color: var(--motm-text-muted); }

  :global(.motm-cal [data-selected] > *) {
    background-color: var(--motm-pink) !important;
    color: #fff !important;
  }
  :global(.motm-cal [data-today]:not([data-selected]) > *) {
    background-color: var(--motm-pink-light) !important;
    color: var(--motm-pink-dark) !important;
  }
</style>
