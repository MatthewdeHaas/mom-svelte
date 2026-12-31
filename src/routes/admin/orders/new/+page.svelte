<script lang="ts">
  import type { PageData, ActionData } from './$types';
  import { enhance } from '$app/forms';
  import SearchSelect from '$lib/components/search-select.svelte';
  import DatePicker from '$lib/components/date-picker.svelte';
  import { formatDateDisplay } from '$lib/utils/dates';

  const { data, form }: { data: PageData; form: ActionData } = $props();

  const errors = $derived(form?.errors as Record<string, string> | undefined);
  const serverError = $derived(form?.error as string | undefined);

  // Searchable selects and date pickers hold their own state; a failed
  // submit keeps what the user chose, so only the plain inputs use `form`.
  let companyId = $state('');
  let recipeId = $state('');
  let shipmentDate = $state('');
  let servingDate = $state('');

  type Storage = 'ambient' | 'chilled' | 'frozen';
  type Status = 'pending' | 'confirmed';
  let storage = $state<Storage>('ambient');
  let status = $state<Status>('pending');

  let submitting = $state(false);

  const STORAGE_OPTIONS: { value: Storage; label: string }[] = [
    { value: 'ambient', label: 'Ambient' },
    { value: 'chilled', label: 'Chilled' },
    { value: 'frozen', label: 'Frozen' },
  ];
  const STATUS_OPTIONS: { value: Status; label: string }[] = [
    { value: 'pending', label: 'Pending' },
    { value: 'confirmed', label: 'Confirmed' },
  ];

  const companyName = $derived(data.companies.find((c) => c.id === companyId)?.name ?? '');
  const recipeName = $derived(data.recipes.find((r) => r.id === recipeId)?.name ?? '');

  function daysBetween(from: string, to: string): number {
    const ms = new Date(`${to}T00:00:00`).getTime() - new Date(`${from}T00:00:00`).getTime();
    return Math.round(ms / 86_400_000);
  }

  /** How far ahead the order ships, shown under the dates. */
  const gap = $derived(
    shipmentDate && servingDate ? daysBetween(shipmentDate, servingDate) : null,
  );
  const gapText = $derived.by(() => {
    if (gap === null) return '';
    if (gap < 0) return 'Shipment is after serving. Fix the dates before creating.';
    if (gap === 0) return 'Ships on the serving day.';
    return `Ships ${gap} ${gap === 1 ? 'day' : 'days'} before serving.`;
  });

  const summary = $derived.by(() => {
    const parts: string[] = [];
    if (recipeName) parts.push(recipeName);
    if (companyName) parts.push(`for ${companyName}`);
    if (shipmentDate) parts.push(`ships ${formatDateDisplay(shipmentDate)}`);
    if (servingDate) parts.push(`serves ${formatDateDisplay(servingDate)}`);
    return parts.length ? parts.join(' · ') : 'Fill in the details to see a summary';
  });
</script>

<style>
  .back-link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 13px;
    color: var(--motm-text-muted);
    text-decoration: none;
    margin-bottom: 16px;
  }
  .back-link:hover { color: var(--motm-text); }

  .page-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    margin-bottom: 20px;
    flex-wrap: wrap;
  }
  .page-title { font-size: 22px; font-weight: 600; color: var(--motm-text); letter-spacing: -0.02em; }
  .page-sub { font-size: 13.5px; color: var(--motm-text-muted); margin-top: 3px; }

  .stack { display: flex; flex-direction: column; gap: 16px; }

  .card {
    background: #fff;
    border: 1px solid var(--motm-border);
    border-radius: 10px;
  }
  .card-header {
    padding: 14px 20px 12px;
    border-bottom: 1px solid var(--motm-border);
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .card-title { font-size: 13.5px; font-weight: 600; color: var(--motm-text); }
  .card-sub { font-size: 12px; color: var(--motm-text-muted); }
  .card-body { padding: 18px 20px 20px; }

  .grid-2 { display: grid; grid-template-columns: 1fr 1fr; gap: 18px 20px; }
  .grid-4 { display: grid; grid-template-columns: 2fr 1fr 1fr 1fr; gap: 18px 20px; }
  .grid-2 > .field, .grid-4 > .field { min-width: 0; }

  .field { display: flex; flex-direction: column; gap: 6px; }
  .field > label, .label { font-size: 12.5px; font-weight: 500; color: var(--motm-text); }
  .hint { font-size: 11.5px; color: var(--motm-text-muted); }
  .field-error { font-size: 11.5px; color: #A32D2D; }
  .gap-note { font-size: 12px; color: var(--motm-text-muted); margin-top: 2px; }
  .gap-note.bad { color: #A32D2D; }

  input[type="text"], input[type="number"], textarea {
    width: 100%;
    box-sizing: border-box;
    padding: 8px 10px;
    border: 1px solid var(--motm-border);
    border-radius: 7px;
    font-size: 13.5px;
    font-family: inherit;
    color: var(--motm-text);
    background: #fff;
    outline: none;
    transition: border-color 120ms;
  }
  input:focus, textarea:focus { border-color: var(--motm-pink); }
  input.error { border-color: #E24B4A; }

  textarea { min-height: 132px; resize: vertical; line-height: 1.5; }

  /* Segmented text buttons for storage and starting status */
  .segmented {
    display: inline-flex;
    border: 1px solid var(--motm-border);
    border-radius: 8px;
    padding: 3px;
    gap: 3px;
    background: #FAF8F6;
    width: fit-content;
  }
  .segmented button {
    padding: 6px 14px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--motm-text-muted);
    font-size: 13px;
    font-family: inherit;
    font-weight: 500;
    cursor: pointer;
    transition: background 120ms, color 120ms;
  }
  .segmented button:hover { color: var(--motm-text); }
  .segmented button[aria-pressed="true"] {
    background: #fff;
    color: var(--motm-pink-dark);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
  }

  .card-wide-row { margin-top: 18px; display: grid; grid-template-columns: 1fr 1fr; gap: 18px 20px; }

  /* Sticky summary bar keeps the actions visible on a long form. */
  .summary-bar {
    position: sticky;
    bottom: 0;
    margin-top: 4px;
    padding: 12px 16px;
    background: #fff;
    border: 1px solid var(--motm-border);
    border-radius: 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    box-shadow: 0 -4px 16px rgba(0, 0, 0, 0.04);
  }
  .summary-text {
    font-size: 13px;
    color: var(--motm-text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .summary-text.empty { color: var(--motm-text-muted); }
  .actions { display: flex; gap: 10px; flex-shrink: 0; }

  .btn {
    padding: 8px 16px;
    border-radius: 8px;
    font-size: 13.5px;
    font-weight: 500;
    font-family: inherit;
    cursor: pointer;
    border: none;
    text-decoration: none;
    display: inline-flex;
    align-items: center;
  }
  .btn-primary { background: var(--motm-pink); color: #fff; }
  .btn-primary:hover:not(:disabled) { background: var(--motm-pink-dark); }
  .btn-primary:disabled { opacity: 0.5; cursor: not-allowed; }
  .btn-ghost { background: transparent; color: var(--motm-text-muted); border: 1px solid var(--motm-border); }
  .btn-ghost:hover { background: #FAF8F6; color: var(--motm-text); }

  .alert {
    padding: 10px 14px;
    border-radius: 8px;
    font-size: 13px;
    background: #FEE2E2;
    color: #991B1B;
    margin-bottom: 16px;
  }

  @media (max-width: 900px) {
    .grid-2, .grid-4, .card-wide-row { grid-template-columns: 1fr; }
  }
</style>

<a href="/admin/orders" class="back-link">← Orders</a>

<div class="page-head">
  <div>
    <h1 class="page-title">New order</h1>
    <p class="page-sub">Create one order for a company. Required fields are marked by their error messages once you submit.</p>
  </div>
</div>

{#if serverError}
  <div class="alert">{serverError}</div>
{/if}

<form
  method="POST"
  action="?/create"
  use:enhance={() => {
    submitting = true;
    return async ({ update }) => {
      submitting = false;
      await update();
    };
  }}
>
  <div class="stack">
    <!-- Who and what -->
    <section class="card">
      <div class="card-header">
        <p class="card-title">Company and recipe</p>
        <p class="card-sub">Type to search, for example “chkn” finds “chicken”</p>
      </div>
      <div class="card-body">
        <div class="grid-2">
          <div class="field">
            <span class="label">Company</span>
            <SearchSelect
              options={data.companies}
              bind:value={companyId}
              name="company_id"
              placeholder="Search companies…"
              emptyLabel="No company matches"
              hasError={!!errors?.company_id}
            />
            {#if errors?.company_id}<span class="field-error">{errors.company_id}</span>{/if}
          </div>
          <div class="field">
            <span class="label">Recipe</span>
            <SearchSelect
              options={data.recipes}
              bind:value={recipeId}
              name="recipe_id"
              placeholder="Search recipes…"
              emptyLabel="No recipe matches"
              hasError={!!errors?.recipe_id}
            />
            {#if errors?.recipe_id}<span class="field-error">{errors.recipe_id}</span>{/if}
          </div>
        </div>
      </div>
    </section>

    <!-- When -->
    <section class="card">
      <div class="card-header">
        <p class="card-title">Dates</p>
        <p class="card-sub">Shipment goes out before the serving day</p>
      </div>
      <div class="card-body">
        <div class="grid-2">
          <div class="field">
            <span class="label">Shipment date</span>
            <DatePicker name="shipment_date" bind:value={shipmentDate} hasError={!!errors?.shipment_date} />
            {#if errors?.shipment_date}<span class="field-error">{errors.shipment_date}</span>{/if}
          </div>
          <div class="field">
            <span class="label">Serving date</span>
            <DatePicker name="serving_date" bind:value={servingDate} hasError={!!errors?.serving_date} />
            {#if errors?.serving_date}<span class="field-error">{errors.serving_date}</span>{/if}
          </div>
        </div>
        {#if gapText}
          <p class="gap-note" class:bad={gap !== null && gap < 0}>{gapText}</p>
        {/if}
      </div>
    </section>

    <!-- Order -->
    <section class="card">
      <div class="card-header">
        <p class="card-title">Order</p>
        <p class="card-sub">Starting status and storage apply to every order here</p>
      </div>
      <div class="card-body">
        <div class="grid-4">
          <div class="field">
            <label for="meal_category">Meal category</label>
            <input id="meal_category" name="meal_category" type="text" placeholder="e.g. Lunch" class:error={errors?.meal_category} required />
            {#if errors?.meal_category}<span class="field-error">{errors.meal_category}</span>{/if}
          </div>
          <div class="field">
            <label for="amount">Order amount</label>
            <input id="amount" name="amount" type="number" min="0.01" step="any" placeholder="0" class:error={errors?.amount} required />
            {#if errors?.amount}<span class="field-error">{errors.amount}</span>{:else}<span class="hint">Meals on this order</span>{/if}
          </div>
          <div class="field">
            <label for="portion_size">Portion size</label>
            <input id="portion_size" name="portion_size" type="number" min="0" step="any" placeholder="Not set" class:error={errors?.portion_size} />
            {#if errors?.portion_size}<span class="field-error">{errors.portion_size}</span>{:else}<span class="hint">Blank = not set. Shopping list needs it.</span>{/if}
          </div>
          <div class="field">
            <label for="day">Day</label>
            <input id="day" name="day" type="number" min="1" max="7" step="1" placeholder="1–7" class:error={errors?.day} />
            {#if errors?.day}<span class="field-error">{errors.day}</span>{:else}<span class="hint">Optional</span>{/if}
          </div>
        </div>

        <div class="card-wide-row">
          <div class="field">
            <span class="label">Storage</span>
            <div class="segmented" role="group" aria-label="Storage">
              {#each STORAGE_OPTIONS as opt}
                <button type="button" aria-pressed={storage === opt.value} onclick={() => (storage = opt.value)}>{opt.label}</button>
              {/each}
            </div>
            <input type="hidden" name="storage" value={storage} />
          </div>
          <div class="field">
            <span class="label">Starting status</span>
            <div class="segmented" role="group" aria-label="Starting status">
              {#each STATUS_OPTIONS as opt}
                <button type="button" aria-pressed={status === opt.value} onclick={() => (status = opt.value)}>{opt.label}</button>
              {/each}
            </div>
            <input type="hidden" name="status" value={status} />
          </div>
        </div>
      </div>
    </section>

    <!-- Notes -->
    <section class="card">
      <div class="card-header">
        <p class="card-title">Client note</p>
        <p class="card-sub">Optional. Shown on the order and its exports</p>
      </div>
      <div class="card-body">
        <textarea id="client" name="client" aria-label="Client note" placeholder="Anything the kitchen or driver should know about this order…"></textarea>
      </div>
    </section>

    <!-- Summary + actions, stays visible while scrolling -->
    <div class="summary-bar">
      <p class="summary-text" class:empty={!companyName && !recipeName && !servingDate && !shipmentDate}>
        {summary}
      </p>
      <div class="actions">
        <a href="/admin/orders" class="btn btn-ghost">Cancel</a>
        <button type="submit" class="btn btn-primary" disabled={submitting}>
          {submitting ? 'Creating…' : 'Create order'}
        </button>
      </div>
    </div>
  </div>
</form>
