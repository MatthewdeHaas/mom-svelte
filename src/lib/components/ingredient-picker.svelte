<script lang="ts">
  import SearchSelect from '$lib/components/search-select.svelte';

  /** Ingredient-specific wording over the generic SearchSelect. */
  let {
    options,
    value = $bindable(''),
    formId,
    name = 'ingredient_id',
    hasError = false,
  }: {
    options: { id: string; name: string }[];
    value?: string;
    formId: string;
    name?: string;
    hasError?: boolean;
  } = $props();
</script>

<SearchSelect
  {options}
  bind:value
  {formId}
  {name}
  {hasError}
  placeholder="Search ingredients…"
  emptyLabel="No ingredient matches"
/>
