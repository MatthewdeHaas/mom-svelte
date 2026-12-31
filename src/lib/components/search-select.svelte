<script lang="ts">
  import { fuzzyFilter } from '$lib/utils/fuzzy';

  /**
   * Searchable select: type to fuzzy-filter, then use ↑/↓ and Enter (or click).
   * The chosen id is posted through a hidden input named `name`. Pass `formId`
   * when the input sits outside its form.
   * ↑/↓ and Enter (or click) to choose. The chosen id is posted through a
   * hidden input bound to `formId`, so it can sit outside the form.
   */
  let {
    options,
    value = $bindable(''),
    formId,
    name = 'id',
    placeholder = 'Search…',
    emptyLabel = 'No matches',
    hasError = false,
    limit = 50,
  }: {
    options: { id: string; name: string }[];
    value?: string;
    formId?: string;
    name?: string;
    placeholder?: string;
    emptyLabel?: string;
    hasError?: boolean;
    limit?: number;
  } = $props();

  const listId = `search-list-${Math.random().toString(36).slice(2, 8)}`;

  let query = $state('');
  let open = $state(false);
  let active = $state(0);

  const selectedName = $derived(options.find((o) => o.id === value)?.name ?? '');
  const matches = $derived(fuzzyFilter(options, query, (o) => o.name, limit));

  function choose(id: string) {
    value = id;
    query = '';
    open = false;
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
      choose(matches[active].id);
    } else if (e.key === 'Escape') {
      open = false;
      query = '';
    }
  }
</script>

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
    class:error={hasError}
    value={open ? query : selectedName}
    oninput={onInput}
    onfocus={onFocus}
    onblur={onBlur}
    onkeydown={onKeydown}
  />
  <input type="hidden" {name} value={value} form={formId} />

  {#if open}
    <ul id={listId} class="menu" role="listbox">
      {#each matches as opt, i (opt.id)}
        <li
          role="option"
          aria-selected={i === active}
          class:active={i === active}
          onmousedown={(e) => { e.preventDefault(); choose(opt.id); }}
          onmouseenter={() => (active = i)}
        >
          {opt.name}
        </li>
      {:else}
        <li class="empty">{emptyLabel} “{query}”</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .picker { position: relative; min-width: 180px; }
  .picker input[type="text"] {
    width: 100%;
    box-sizing: border-box;
  }
  .menu {
    position: absolute;
    z-index: 20;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    max-height: 240px;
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
    padding: 6px 8px;
    border-radius: 6px;
    font-size: 13px;
    color: var(--motm-text);
    cursor: pointer;
  }
  .menu li.active { background: var(--motm-pink-light); color: var(--motm-pink-dark); }
  .menu li.empty { color: var(--motm-text-muted); cursor: default; }
  .menu li.empty:hover { background: none; }
</style>
