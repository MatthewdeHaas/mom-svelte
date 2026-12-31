<script lang="ts">
  import type { PageData, ActionData } from './$types';
  import { enhance } from '$app/forms';

  const { data, form }: { data: PageData; form: ActionData } = $props();

  // Re-populate on a validation failure; otherwise start blank.
  const v = $derived((form?.values ?? {}) as Record<string, string>);
  const errors = $derived(form?.errors as Record<string, string> | undefined);
  const serverError = $derived(form?.error as string | undefined);

  let submitting = $state(false);
  let quantity = $state('1');
  const qty = $derived(Math.max(1, Math.min(data.maxQuantity, Number.parseInt(quantity, 10) || 1)));
</script>

<style>
  .back-link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 13px;
    color: var(--motm-text-muted);
    text-decoration: none;
    margin-bottom: 20px;
  }
  .back-link:hover { color: var(--motm-text); }
  .page-title { font-size: 22px; font-weight: 600; color: var(--motm-text); letter-spacing: -0.02em; }
  .page-sub { font-size: 13.5px; color: var(--motm-text-muted); margin-top: 3px; margin-bottom: 24px; }

  .card {
    background: #fff;
    border: 1px solid var(--motm-border);
    border-radius: 10px;
    max-width: 760px;
  }
  .card-header { padding: 16px 20px 12px; border-bottom: 1px solid var(--motm-border); }
  .card-title { font-size: 14px; font-weight: 600; color: var(--motm-text); }
  .card-sub { font-size: 12.5px; color: var(--motm-text-muted); margin-top: 2px; }
  .card-body { padding: 18px 20px; display: grid; grid-template-columns: 1fr 1fr; gap: 16px 18px; }
  .card-footer {
    padding: 14px 20px;
    border-top: 1px solid var(--motm-border);
    display: flex;
    justify-content: flex-end;
    gap: 10px;
  }

  .field { display: flex; flex-direction: column; gap: 5px; min-width: 0; }
  .field label { font-size: 12.5px; font-weight: 500; color: var(--motm-text); }
  .hint { font-size: 11.5px; color: var(--motm-text-muted); }
  .field-error { font-size: 11.5px; color: #A32D2D; }

  input, select {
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
  input:focus, select:focus { border-color: var(--motm-pink); }
  input.error, select.error { border-color: #E24B4A; }

  .alert {
    max-width: 760px;
    padding: 10px 14px;
    border-radius: 8px;
    font-size: 13px;
    background: #FEE2E2;
    color: #991B1B;
    margin-bottom: 16px;
  }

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

  @media (max-width: 640px) {
    .card-body { grid-template-columns: 1fr; }
  }
</style>

<a href="/admin/orders" class="back-link">← Orders</a>

<h1 class="page-title">New order</h1>
<p class="page-sub">Create an order for a company. Use the quantity to make several identical orders at once.</p>

{#if serverError}
  <div class="alert">{serverError}</div>
{/if}

<div class="card">
  <div class="card-header">
    <p class="card-title">Order details</p>
    <p class="card-sub">Problems are shown under each field</p>
  </div>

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
    <div class="card-body">
      <div class="field">
        <label for="company_id">Company</label>
        <select id="company_id" name="company_id" class:error={errors?.company_id} required>
          <option value="">Choose a company…</option>
          {#each data.companies as c}
            <option value={c.id} selected={v.company_id === c.id}>{c.name}</option>
          {/each}
        </select>
        {#if errors?.company_id}<span class="field-error">{errors.company_id}</span>{/if}
      </div>

      <div class="field">
        <label for="recipe_id">Recipe</label>
        <select id="recipe_id" name="recipe_id" class:error={errors?.recipe_id} required>
          <option value="">Choose a recipe…</option>
          {#each data.recipes as r}
            <option value={r.id} selected={v.recipe_id === r.id}>{r.name}</option>
          {/each}
        </select>
        {#if errors?.recipe_id}<span class="field-error">{errors.recipe_id}</span>{/if}
      </div>

      <div class="field">
        <label for="serving_date">Serving date</label>
        <input id="serving_date" name="serving_date" type="date" class:error={errors?.serving_date} value={v.serving_date ?? ''} required />
        {#if errors?.serving_date}<span class="field-error">{errors.serving_date}</span>{/if}
      </div>

      <div class="field">
        <label for="shipment_date">Shipment date</label>
        <input id="shipment_date" name="shipment_date" type="date" class:error={errors?.shipment_date} value={v.shipment_date ?? ''} required />
        {#if errors?.shipment_date}<span class="field-error">{errors.shipment_date}</span>{/if}
      </div>

      <div class="field">
        <label for="meal_category">Meal category</label>
        <input id="meal_category" name="meal_category" type="text" placeholder="e.g. Lunch" class:error={errors?.meal_category} value={v.meal_category ?? ''} required />
        {#if errors?.meal_category}<span class="field-error">{errors.meal_category}</span>{/if}
      </div>

      <div class="field">
        <label for="amount">Meals per order</label>
        <input id="amount" name="amount" type="number" min="0.01" step="any" class:error={errors?.amount} value={v.amount ?? ''} required />
        {#if errors?.amount}<span class="field-error">{errors.amount}</span>{/if}
      </div>

      <div class="field">
        <label for="portion_size">Portion size <span class="hint">(optional)</span></label>
        <input id="portion_size" name="portion_size" type="number" min="0" step="any" class:error={errors?.portion_size} value={v.portion_size ?? ''} />
        {#if errors?.portion_size}<span class="field-error">{errors.portion_size}</span>{/if}
      </div>

      <div class="field">
        <label for="day">Day <span class="hint">(optional, 1–7)</span></label>
        <input id="day" name="day" type="number" min="1" max="7" step="1" class:error={errors?.day} value={v.day ?? ''} />
        {#if errors?.day}<span class="field-error">{errors.day}</span>{/if}
      </div>

      <div class="field">
        <label for="storage">Storage</label>
        <select id="storage" name="storage">
          <option value="ambient" selected={v.storage === 'ambient' || !v.storage}>Ambient</option>
          <option value="chilled" selected={v.storage === 'chilled'}>Chilled</option>
          <option value="frozen" selected={v.storage === 'frozen'}>Frozen</option>
        </select>
      </div>

      <div class="field">
        <label for="status">Starting status</label>
        <select id="status" name="status">
          <option value="pending" selected={v.status !== 'confirmed'}>Pending</option>
          <option value="confirmed" selected={v.status === 'confirmed'}>Confirmed</option>
        </select>
      </div>

      <div class="field">
        <label for="client">Client note <span class="hint">(optional)</span></label>
        <input id="client" name="client" type="text" value={v.client ?? ''} />
      </div>

      <div class="field">
        <label for="quantity">Number of orders</label>
        <input
          id="quantity"
          name="quantity"
          type="number"
          min="1"
          max={data.maxQuantity}
          step="1"
          bind:value={quantity}
          class:error={errors?.quantity}
        />
        {#if errors?.quantity}
          <span class="field-error">{errors.quantity}</span>
        {:else}
          <span class="hint">Creates {qty} identical {qty === 1 ? 'order' : 'orders'} (max {data.maxQuantity})</span>
        {/if}
      </div>
    </div>

    <div class="card-footer">
      <a href="/admin/orders" class="btn btn-ghost">Cancel</a>
      <button type="submit" class="btn btn-primary" disabled={submitting}>
        {submitting ? 'Creating…' : `Create ${qty} ${qty === 1 ? 'order' : 'orders'}`}
      </button>
    </div>
  </form>
</div>
