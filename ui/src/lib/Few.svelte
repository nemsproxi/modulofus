<script lang="ts" generics="T">
  import type { Snippet } from 'svelte'

  /** Quelques lignes, le reste sur demande. */
  let { list, most = 6, by, children }: { list: readonly T[]; most?: number; by: (one: T, i: number) => string | number; children: Snippet<[T, number]> } = $props()
  let whole = $state(false)
</script>

<div class="list">{#each whole ? list : list.slice(0, most) as one, i (by(one, i))}{@render children(one, i)}{/each}</div>
{#if list.length > most}<button class="more" aria-expanded={whole} onclick={() => (whole = !whole)}>{whole ? 'Voir moins' : 'Voir plus'}</button>{/if}
