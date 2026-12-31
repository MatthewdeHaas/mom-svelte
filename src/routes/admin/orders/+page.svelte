<script lang="ts">
  import type { PageData, ActionData } from './$types';
  import type { OrderSource, OrderStatus } from '$lib/types';
  import { goto } from '$app/navigation';
  import { page } from '$app/stores';
  import { enhance } from '$app/forms';
  import { formatWeekDisplay } from '$lib/utils/dates';
  import {
    emptyOrderFilters,
    hasOrderFilters,
    orderFiltersToSearchParams,
    type OrderListFilters,
  } from '$lib/utils/order-filters';
  import Pagination from '$lib/components/Pagination.svelte';
  import WeekFilter from '$lib/components/week-filter.svelte';
  import * as AlertDialog from '$lib/components/ui/alert-dialog/index.js';

  const { data, form }: { data: PageData; form: ActionData } = $props();

  const STATUS_OPTIONS: { value: OrderStatus; label: string }[] = [
    { value: 'pending',   label: 'Pending' },
    { value: 'confirmed', label: 'Confirmed' },
    { value: 'fulfilled', label: 'Fulfilled' },
    { value: 'cancelled', label: 'Cancelled' },
  ];

  const SOURCE_OPTIONS: { value: OrderSource; label: string }[] = [
    { value: 'admin_manual',   label: 'Admin manual' },
    { value: 'excel_import',   label: 'Excel import' },
    { value: 'client_portal',  label: 'Client portal' },
  ];

  const statusConfig: Record<string, { label: string; color: string; bg: string }> = {
    pending:   { label: 'Pending',   color: '#92600A', bg: '#FEF3C7' },
    confirmed: { label: 'Confirmed', color: '#1D6A8F', bg: '#DBEAFE' },
    fulfilled: { label: 'Fulfilled', color: '#1F6648', bg: '#D1FAE5' },
    cancelled: { label: 'Cancelled', color: '#6B4A4A', bg: '#F3E8E8' },
  };

  // Local filter state — mirrors the URL (the URL is the source of truth).
  let filters = $state<OrderListFilters>(emptyOrderFilters());

  $effect(() => { filters = structuredClone(data.filters); });

  // Bulk selection state
  let selected = $state(new Set<string>());
  let bulkTarget = $state<string>('');
  let deleteOpen = $state(false);

  const allSelected = $derived(
    data.orders.length > 0 && data.orders.every(o => selected.has(o.id))
  );

  const weekLabel = $derived(formatWeekDisplay(data.week.from, data.week.to));

  function toggleAll() {
    if (allSelected) {
      selected = new Set();
    } else {
      selected = new Set(data.orders.map(o => o.id));
    }
  }

  function toggleOrder(id: string) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }

  function toggleValue<T extends string>(list: T[], v: T): T[] {
    return list.includes(v) ? list.filter(x => x !== v) : [...list, v];
  }

  function summary(n: number, allLabel: string): string {
    return n > 0 ? `${n} selected` : allLabel;
  }

  let debounceTimer: ReturnType<typeof setTimeout>;

  function applyFilters() {
    const params = orderFiltersToSearchParams(filters);
    // Keep per_page if set; the page resets because it isn't carried over.
    const currentPerPage = $page.url.searchParams.get('per_page');
    if (currentPerPage) params.set('per_page', currentPerPage);
    selected = new Set();
    goto(`?${params.toString()}`, { replaceState: true, keepFocus: true, noScroll: true });
  }

  function onSearchInput(e: Event) {
    filters.q = (e.target as HTMLInputElement).value;
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(applyFilters, 300);
  }

  // Week picker: sets the from/to pair for one date field to a Mon–Sun week.
  function setWeek(field: 'serving' | 'shipment', from: string, to: string) {
    if (field === 'serving') {
      filters.serving_from = from;
      filters.serving_to = to;
    } else {
      filters.shipment_from = from;
      filters.shipment_to = to;
    }
    applyFilters();
  }

  function clearWeek(field: 'serving' | 'shipment') {
    setWeek(field, '', '');
  }

  function clearFilters() {
    filters = emptyOrderFilters();
    applyFilters();
  }

  const hasActiveFilters = $derived(hasOrderFilters(filters));

  function formatDate(val: string | Date): string {
    return new Date(val).toLocaleDateString('en-GB', {
      day: 'numeric', month: 'short', year: 'numeric',
    });
  }
</script>

<style>
  .page-header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: 24px;
    gap: 16px;
    flex-wrap: wrap;
  }

  /* Layout: the sidebar scales with the viewport so date pickers never squash. */
  .layout {
    display: grid;
    grid-template-columns: clamp(250px, 22vw, 330px) minmax(0, 1fr);
    gap: 20px;
    align-items: start;
  }
  @media (max-width: 860px) {
    .layout { grid-template-columns: 1fr; }
    .sidebar { display: none; }
  }

  /* Sidebar */
  .sidebar {
    background: #fff;
    border: 1px solid var(--motm-border);
    border-radius: 10px;
    overflow: hidden;
    position: sticky;
    top: 72px;
  }
  .sidebar-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 16px 12px;
    border-bottom: 1px solid var(--motm-border);
  }
  .sidebar-title {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--motm-text-muted);
  }
  .clear-btn {
    font-size: 12px;
    color: var(--motm-pink);
    background: transparent;
    border: none;
    cursor: pointer;
    font-family: inherit;
    font-weight: 500;
    padding: 0;
    transition: color 120ms;
  }
  .clear-btn:hover { color: var(--motm-pink-dark); }
  .clear-btn:disabled { color: var(--motm-text-muted); cursor: default; }

  .filter-group {
    padding: 14px 16px;
    border-bottom: 1px solid var(--motm-border);
  }
  .filter-group:last-child { border-bottom: none; }
  .filter-label {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--motm-text);
    margin-bottom: 8px;
    display: block;
  }

  input[type="date"] {
    width: 100%;
    padding: 6px 8px;
    border: 1px solid var(--motm-border);
    border-radius: 7px;
    font-size: 12.5px;
    font-family: inherit;
    color: var(--motm-text);
    background: #fff;
    outline: none;
    transition: border-color 120ms;
    box-sizing: border-box;
  }
  input[type="date"]:focus { border-color: var(--motm-pink); }

  .date-range { display: flex; flex-direction: column; gap: 8px; margin-top: 14px; }
  .date-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .date-range-label {
    width: 36px;
    flex-shrink: 0;
    font-size: 11.5px;
    color: var(--motm-text-muted);
    margin: 0;
  }
  .date-row input[type="date"] { flex: 1; min-width: 0; }

  /* Multi-select dropdowns (collapsed by default) */
  .multi {
    border: 1px solid var(--motm-border);
    border-radius: 7px;
    background: #fff;
  }
  .multi > summary {
    list-style: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 9px;
    font-size: 12.5px;
    color: var(--motm-text);
    cursor: pointer;
    user-select: none;
  }
  .multi > summary::-webkit-details-marker { display: none; }
  .multi[open] > summary { border-bottom: 1px solid var(--motm-border); }
  .multi-count { color: var(--motm-text-muted); font-size: 12px; }
  .multi-count.active { color: var(--motm-pink-dark); font-weight: 600; }
  .chev {
    flex-shrink: 0;
    color: var(--motm-text-muted);
    transition: transform 120ms;
  }
  .multi[open] .chev { transform: rotate(180deg); }
  .multi-list { padding: 6px; max-height: 240px; overflow-y: auto; }
  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 6px;
    border-radius: 6px;
    font-size: 12.5px;
    color: var(--motm-text);
    cursor: pointer;
  }
  .check-row:hover { background: #FAF8F6; }
  .check-row input {
    width: 14px;
    height: 14px;
    margin: 0;
    cursor: pointer;
    accent-color: var(--motm-pink);
  }

  /* Toggle pills for frozen/chilled */
  .toggle-group { display: flex; gap: 6px; flex-wrap: wrap; }
  .toggle-pill {
    padding: 4px 10px;
    border-radius: 20px;
    font-size: 12px;
    font-weight: 500;
    font-family: inherit;
    cursor: pointer;
    border: 1.5px solid var(--motm-border);
    background: #fff;
    color: var(--motm-text-muted);
    transition: all 120ms;
  }
  .toggle-pill:hover { border-color: var(--motm-pink); color: var(--motm-text); }
  .toggle-pill.active {
    background: var(--motm-pink-light);
    border-color: var(--motm-pink);
    color: var(--motm-pink-dark);
  }

  /* Toolbar + search */
  .toolbar {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 16px;
    flex-wrap: wrap;
  }
  .search-wrap {
    position: relative;
    flex: 1;
    min-width: 200px;
    max-width: 360px;
  }
  .search-icon {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    width: 14px;
    height: 14px;
    color: var(--motm-text-muted);
    pointer-events: none;
  }
  .search-input {
    width: 100%;
    padding: 7px 12px 7px 32px;
    border: 1px solid var(--motm-border);
    border-radius: 8px;
    font-size: 13.5px;
    font-family: inherit;
    background: #fff;
    color: var(--motm-text);
    outline: none;
    transition: border-color 120ms;
    box-sizing: border-box;
  }
  .search-input:focus { border-color: var(--motm-pink); }
  .search-input::placeholder { color: var(--motm-text-muted); }
  .toggle-btn {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 12px;
    border: 1px solid var(--motm-border);
    border-radius: 8px;
    font-size: 13px;
    font-family: inherit;
    background: #fff;
    color: var(--motm-text-muted);
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 120ms, color 120ms, background 120ms;
  }
  .toggle-btn:hover { border-color: var(--motm-pink); color: var(--motm-text); }
  .toggle-btn.active {
    background: var(--motm-pink-light);
    border-color: #EAC4D0;
    color: var(--motm-pink-dark);
  }
  .toggle-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.5;
  }
  .toggle-btn.active .toggle-dot { opacity: 1; }
  .result-count {
    font-size: 12.5px;
    color: var(--motm-text-muted);
    flex: 1;
    white-space: nowrap;
  }
  .import-btn {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 14px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 500;
    font-family: inherit;
    background: var(--motm-pink);
    color: #fff;
    border: none;
    cursor: pointer;
    text-decoration: none;
    transition: background 120ms;
    white-space: nowrap;
  }
  .import-btn:hover { background: var(--motm-pink-dark); }

  /* Table */
  .table-wrap {
    background: #fff;
    border: 1px solid var(--motm-border);
    border-radius: 10px;
    overflow-x: auto;
  }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  thead tr { border-bottom: 1px solid var(--motm-border); }
  th {
    text-align: left;
    padding: 10px 14px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--motm-text-muted);
    white-space: nowrap;
    background: #FAF8F6;
  }
  td {
    padding: 11px 14px;
    color: var(--motm-text);
    border-bottom: 1px solid var(--motm-border);
    vertical-align: middle;
  }
  tbody tr:last-child td { border-bottom: none; }
  tbody tr:hover td { background: #FAF8F6; }
  tbody tr.row-inactive td { color: var(--motm-text-muted); background: #F4F2EF; }
  tbody tr.row-inactive:hover td { background: #EDEAE6; }
  .td-muted { color: var(--motm-text-muted); font-size: 12.5px; }

  .status-badge {
    display: inline-flex;
    padding: 2px 8px;
    border-radius: 5px;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
  }
  .inactive-tag {
    display: inline-flex;
    margin-left: 6px;
    padding: 2px 6px;
    border-radius: 4px;
    font-size: 11px;
    font-weight: 500;
    background: #E5E5E3;
    color: #555;
    white-space: nowrap;
  }
  .source-badge {
    display: inline-flex;
    padding: 2px 7px;
    border-radius: 4px;
    font-size: 11px;
    font-weight: 500;
    background: #F3F3F1;
    color: #666;
    white-space: nowrap;
  }
  .flag-dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 3px;
  }
  .empty-state {
    padding: 56px;
    text-align: center;
    color: var(--motm-text-muted);
    font-size: 13.5px;
  }
  .empty-title { font-weight: 500; color: var(--motm-text); margin-bottom: 4px; }

  /* Bulk action bar */
  .bulk-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    background: #F8F6F4;
    border: 1px solid var(--motm-border);
    border-radius: 8px;
    margin-bottom: 12px;
    flex-wrap: wrap;
  }
  .bulk-bar-label {
    font-size: 12.5px;
    color: var(--motm-text-muted);
    margin-right: auto;
  }
  .bulk-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 6px 12px;
    border-radius: 7px;
    font-size: 12.5px;
    font-weight: 500;
    font-family: inherit;
    border: none;
    cursor: pointer;
    transition: background 120ms, opacity 120ms;
    white-space: nowrap;
  }
  .bulk-btn:disabled { opacity: 0.5; cursor: default; }
  .bulk-btn-apply {
    background: var(--motm-pink);
    color: #fff;
  }
  .bulk-btn-apply:hover:not(:disabled) { background: var(--motm-pink-dark); }
  .bulk-btn-icon {
    padding: 6px 8px;
    background: #FEE2E2;
    color: #991B1B;
  }
  .bulk-btn-icon:hover:not(:disabled) { background: #FECACA; }
  .bulk-btn-restore {
    background: #DBEAFE;
    color: #1D6A8F;
  }
  .bulk-btn-restore:hover:not(:disabled) { background: #BFDBFE; }
  .bulk-btn-week {
    background: #D1FAE5;
    color: #1F6648;
  }
  .bulk-btn-week:hover:not(:disabled) { background: #A7F3D0; }

  .bulk-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .bulk-select {
    padding: 5px 8px;
    border: 1px solid var(--motm-border);
    border-radius: 6px;
    font-size: 12.5px;
    font-family: inherit;
    color: var(--motm-text);
    background: #fff;
    cursor: pointer;
  }
  .bulk-select:focus { border-color: var(--motm-pink); outline: none; }

  /* Confirm dialog */
  .modal-danger-btn {
    display: inline-flex;
    align-items: center;
    padding: 8px 14px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 500;
    font-family: inherit;
    background: #DC2626;
    color: #fff;
    border: none;
    cursor: pointer;
  }
  .modal-danger-btn:hover { background: #B91C1C; }

  /* Checkbox column */
  .cb-cell {
    width: 36px;
    text-align: center;
    padding: 8px 6px !important;
  }
  .cb-cell input[type="checkbox"] {
    width: 15px;
    height: 15px;
    cursor: pointer;
    accent-color: var(--motm-pink);
  }

  /* Success / error banner */
  .bulk-banner {
    padding: 10px 14px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 500;
    margin-bottom: 12px;
  }
  .bulk-banner-success { background: #D1FAE5; color: #1F6648; }
  .bulk-banner-error { background: #FEE2E2; color: #991B1B; }
</style>

<div class="page-header">
  <div>
    <h1 style="font-size: 22px; font-weight: 600; color: var(--motm-text); letter-spacing: -0.02em;">Orders</h1>
    <p style="font-size: 13.5px; color: var(--motm-text-muted); margin-top: 3px;">View and manage all delivery orders</p>
  </div>
</div>

<div class="layout">
  <!-- Filter sidebar -->
  <aside class="sidebar">
    <div class="sidebar-header">
      <span class="sidebar-title">Filters</span>
      <button class="clear-btn" onclick={clearFilters} disabled={!hasActiveFilters}>
        Clear all
      </button>
    </div>

    <!-- Status (+ deactivated visibility) -->
    <div class="filter-group">
      <span class="filter-label">Status</span>
      <details class="multi">
        <summary>
          <span class="multi-count" class:active={filters.statuses.length > 0}>
            {summary(filters.statuses.length, 'All')}
          </span>
          <svg class="chev" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5">
            <polyline points="6 9 12 15 18 9"/>
          </svg>
        </summary>
        <div class="multi-list">
          {#each STATUS_OPTIONS as opt}
            <label class="check-row">
              <input
                type="checkbox"
                checked={filters.statuses.includes(opt.value)}
                onchange={() => { filters.statuses = toggleValue(filters.statuses, opt.value); applyFilters(); }}
              />
              {opt.label}
            </label>
          {/each}
        </div>
      </details>
    </div>

    <!-- Company -->
    <div class="filter-group">
      <span class="filter-label">Company</span>
      <details class="multi">
        <summary>
          <span class="multi-count" class:active={filters.company_ids.length > 0}>
            {summary(filters.company_ids.length, 'All companies')}
          </span>
          <svg class="chev" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5">
            <polyline points="6 9 12 15 18 9"/>
          </svg>
        </summary>
        <div class="multi-list">
          {#each data.companies as company}
            <label class="check-row">
              <input
                type="checkbox"
                checked={filters.company_ids.includes(company.id)}
                onchange={() => { filters.company_ids = toggleValue(filters.company_ids, company.id); applyFilters(); }}
              />
              {company.name}
            </label>
          {/each}
        </div>
      </details>
    </div>

    <!-- Shipment date range -->
    <div class="filter-group">
      <span class="filter-label">Shipment date</span>
      <WeekFilter
        from={filters.shipment_from}
        to={filters.shipment_to}
        onPick={(f, t) => setWeek('shipment', f, t)}
        onClear={() => clearWeek('shipment')}
      />
      <div class="date-range">
        <div class="date-row">
          <p class="date-range-label">From</p>
          <input type="date" bind:value={filters.shipment_from} onchange={applyFilters} />
        </div>
        <div class="date-row">
          <p class="date-range-label">To</p>
          <input type="date" bind:value={filters.shipment_to} onchange={applyFilters} />
        </div>
      </div>
    </div>

    <!-- Serving date range -->
    <div class="filter-group">
      <span class="filter-label">Serving date</span>
      <WeekFilter
        from={filters.serving_from}
        to={filters.serving_to}
        onPick={(f, t) => setWeek('serving', f, t)}
        onClear={() => clearWeek('serving')}
      />
      <div class="date-range">
        <div class="date-row">
          <p class="date-range-label">From</p>
          <input type="date" bind:value={filters.serving_from} onchange={applyFilters} />
        </div>
        <div class="date-row">
          <p class="date-range-label">To</p>
          <input type="date" bind:value={filters.serving_to} onchange={applyFilters} />
        </div>
      </div>
    </div>

    <!-- Order source -->
    <div class="filter-group">
      <span class="filter-label">Source</span>
      <details class="multi">
        <summary>
          <span class="multi-count" class:active={filters.order_sources.length > 0}>
            {summary(filters.order_sources.length, 'All sources')}
          </span>
          <svg class="chev" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5">
            <polyline points="6 9 12 15 18 9"/>
          </svg>
        </summary>
        <div class="multi-list">
          {#each SOURCE_OPTIONS as opt}
            <label class="check-row">
              <input
                type="checkbox"
                checked={filters.order_sources.includes(opt.value)}
                onchange={() => { filters.order_sources = toggleValue(filters.order_sources, opt.value); applyFilters(); }}
              />
              {opt.label}
            </label>
          {/each}
        </div>
      </details>
    </div>

    <!-- Frozen / Chilled -->
    <div class="filter-group">
      <span class="filter-label">Temperature</span>
      <div class="toggle-group">
        <button
          type="button"
          class="toggle-pill"
          class:active={filters.frozen === 'true'}
          onclick={() => {
            filters.frozen = filters.frozen === 'true' ? '' : 'true';
            filters.chilled = '';
            applyFilters();
          }}
        >
          ❄ Frozen
        </button>
        <button
          type="button"
          class="toggle-pill"
          class:active={filters.chilled === 'true'}
          onclick={() => {
            filters.chilled = filters.chilled === 'true' ? '' : 'true';
            filters.frozen = '';
            applyFilters();
          }}
        >
          🧊 Chilled
        </button>
      </div>
    </div>
  </aside>

  <!-- Main table -->
  <div style="min-width: 0;">
    <div class="toolbar">
      <div class="search-wrap">
        <svg class="search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="11" cy="11" r="8"/><path d="m21 21-4.35-4.35"/>
        </svg>
        <input
          class="search-input"
          type="search"
          placeholder="Search company, recipe, client…"
          value={filters.q}
          oninput={onSearchInput}
        />
      </div>
      <span class="result-count">
        {data.pagination.total} {data.pagination.total === 1 ? 'order' : 'orders'}
        {#if hasActiveFilters} (filtered){/if}
      </span>
      <button
        type="button"
        class="toggle-btn"
        class:active={filters.include_inactive}
        aria-pressed={filters.include_inactive}
        onclick={() => { filters.include_inactive = !filters.include_inactive; applyFilters(); }}
      >
        <span class="toggle-dot"></span>
        {filters.include_inactive ? 'Hide deactivated' : 'Show deactivated'}
      </button>
      <a href="/admin/orders/new" class="import-btn">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5">
          <path d="M12 5v14M5 12h14"/>
        </svg>
        New order
      </a>
      <a href="/admin/orders/import" class="import-btn">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5">
          <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
          <polyline points="17 8 12 3 7 8"/>
          <line x1="12" y1="3" x2="12" y2="15"/>
        </svg>
        Import orders
      </a>
    </div>

    {#if form?.action === 'bulkStatus'}
      {#if form.success}
        <div class="bulk-banner bulk-banner-success">
          {form.count} {form.count === 1 ? 'order' : 'orders'} marked as {form.target}
        </div>
      {:else}
        <div class="bulk-banner bulk-banner-error">
          {form.error ?? 'Something went wrong'}
        </div>
      {/if}
    {:else if form?.action === 'bulkActive'}
      {#if form.success}
        <div class="bulk-banner bulk-banner-success">
          {form.count} {form.count === 1 ? 'order' : 'orders'} {form.active ? 'restored' : 'deactivated'}
        </div>
      {:else}
        <div class="bulk-banner bulk-banner-error">
          {form.error ?? 'Something went wrong'}
        </div>
      {/if}
    {/if}

    {#if data.orders.length > 0}
      <div class="bulk-bar">
        <span class="bulk-bar-label">
          {#if selected.size > 0}
            {selected.size} selected (this page)
          {:else}
            {data.orders.length} on this page
          {/if}
        </span>
        <form method="POST" action="?/bulkStatus" use:enhance={() => { return async ({ update }) => { selected = new Set(); bulkTarget = ''; await update(); }; }}>
          {#each [...selected] as id}
            <input type="hidden" name="order_id" value={id} />
          {/each}
          <input type="hidden" name="target_status" value={bulkTarget} />
          <div class="bulk-actions">
            <select class="bulk-select" bind:value={bulkTarget}>
              <option value="">Mark as...</option>
              <option value="pending">Pending</option>
              <option value="confirmed">Confirmed</option>
              <option value="fulfilled">Fulfilled</option>
              <option value="cancelled">Cancelled</option>
            </select>
            <button type="submit" class="bulk-btn bulk-btn-apply" disabled={selected.size === 0 || !bulkTarget}>
              Apply
            </button>
            <button
              type="button"
              class="bulk-btn bulk-btn-icon"
              disabled={selected.size === 0}
              onclick={() => (deleteOpen = true)}
              title="Deactivate selected orders"
              aria-label="Deactivate selected orders"
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <polyline points="3 6 5 6 21 6"/>
                <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/>
                <path d="M10 11v6M14 11v6"/>
                <path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/>
              </svg>
            </button>
          </div>
        </form>
        {#if filters.include_inactive}
          <form method="POST" action="?/bulkActive" use:enhance={() => { return async ({ update }) => { selected = new Set(); await update(); }; }}>
            {#each [...selected] as id}
              <input type="hidden" name="order_id" value={id} />
            {/each}
            <input type="hidden" name="active" value="true" />
            <button type="submit" class="bulk-btn bulk-btn-restore" disabled={selected.size === 0}>
              Restore
            </button>
          </form>
        {/if}
        <form method="POST" action="?/confirmWeek" use:enhance={() => { return async ({ update }) => { selected = new Set(); await update(); }; }}>
          <input type="hidden" name="filters" value={$page.url.search} />
          <button
            type="submit"
            class="bulk-btn bulk-btn-week"
            disabled={data.weekPendingCount === 0}
            title="Confirm every pending order in this serving week that matches the current filters"
          >
            Confirm all pending · week of {weekLabel} ({data.weekPendingCount})
          </button>
        </form>
      </div>
    {/if}

    <div class="table-wrap">
      {#if data.orders.length === 0}
        <div class="empty-state">
          <p class="empty-title">No orders found</p>
          <p>{hasActiveFilters ? 'Try adjusting your filters.' : 'No orders have been created yet.'}</p>
        </div>
      {:else}
        <table>
          <thead>
            <tr>
              <th class="cb-cell">
                <input
                  type="checkbox"
                  checked={allSelected}
                  disabled={data.orders.length === 0}
                  onchange={toggleAll}
                  title="Select all orders on this page"
                />
              </th>
              <th>Company</th>
              <th>Recipe</th>
              <th>Shipment date</th>
              <th>Serving date</th>
              <th>Amount</th>
              <th>Source</th>
              <th>Status</th>
              <th>Flags</th>
            </tr>
          </thead>
          <tbody>
            {#each data.orders as order}
              {@const status = statusConfig[order.status]}
              <tr
                class:row-inactive={!order.active}
                onclick={() => goto(`/admin/orders/${order.id}`)}
                style="cursor: pointer;"
              >
                <td class="cb-cell" onclick={(e) => e.stopPropagation()}>
                  <input
                    type="checkbox"
                    checked={selected.has(order.id)}
                    onchange={() => toggleOrder(order.id)}
                  />
                </td>
                <td style="font-weight: 500;">{order.company_name}</td>
                <td class="td-muted">{order.recipe_name}</td>
                <td class="td-muted">{order.shipment_date ? formatDate(order.shipment_date) : '—'}</td>
                <td class="td-muted">{formatDate(order.serving_date)}</td>
                <td class="td-muted">{order.amount}</td>
                <td>
                  <span class="source-badge">
                    {order.order_source.replace(/_/g, ' ')}
                  </span>
                </td>
                <td>
                  <span
                    class="status-badge"
                    style="background: {status.bg}; color: {status.color};"
                  >
                    {status.label}
                  </span>
                  {#if !order.active}<span class="inactive-tag">Deactivated</span>{/if}
                </td>
                <td class="td-muted">
                  {#if order.frozen}
                    <span class="flag-dot" style="background: #93C5FD;"></span>Frozen
                  {:else if order.chilled}
                    <span class="flag-dot" style="background: #6EE7B7;"></span>Chilled
                  {:else}
                    —
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}

      <Pagination
        page={data.pagination.page}
        totalPages={data.pagination.totalPages}
        total={data.pagination.total}
        perPage={data.pagination.perPage}
      />
    </div>
  </div>
</div>

<AlertDialog.Root bind:open={deleteOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>
        Deactivate {selected.size} {selected.size === 1 ? 'order' : 'orders'}?
      </AlertDialog.Title>
      <AlertDialog.Description>
        Deactivated orders are hidden from the orders list, status counts, exports and the client portal.
        Nothing is erased, and you can restore them any time from “Show deactivated”.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <form
        method="POST"
        action="?/bulkActive"
        use:enhance={() => {
          return async ({ update }) => {
            deleteOpen = false;
            selected = new Set();
            await update();
          };
        }}
      >
        {#each [...selected] as id}
          <input type="hidden" name="order_id" value={id} />
        {/each}
        <input type="hidden" name="active" value="false" />
        <button type="submit" class="modal-danger-btn">Deactivate</button>
      </form>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
