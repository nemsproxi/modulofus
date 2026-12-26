<script lang="ts">
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import { groups, type Pane } from './modules'

  /** Toutes les fenêtres, à cocher d'un clic. */
  let { on, change }: { on: (p: Pane) => boolean; change: (p: Pane, on: boolean) => unknown } = $props()
</script>

{#each groups as g (g.id)}
  <div data-group={g.id}>
    <h3>{g.title}</h3>
    <div class="cells">
      {#each g.panes as p (p.id)}
        <button class="cell" role="switch" aria-checked={on(p)} aria-label={p.name} title={p.tabs?.map((t) => t.name).join(', ')} onclick={() => change(p, !on(p))}>
          <Icon name={p.id as IconName} /><span>{p.name}</span></button>
      {/each}
    </div>
  </div>
{/each}

<style>
  h3 { color: var(--h); font-size: 14px; }
  .cells { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; }
  .cells .cell { display: flex; align-items: center; gap: 8px; width: auto; min-height: 44px; height: auto; padding: 4px 6px 4px 10px; border-radius: 0; background: var(--field); color: var(--mut); transition: background .12s, color .12s, box-shadow .12s, transform .12s; }
  .cells .cell::after { content: none; }
  .cells .cell[aria-checked='true'] { background: var(--field); color: var(--ink); box-shadow: inset 3px 0 0 var(--h); }
  .cells .cell:hover { background: var(--lift); }
  .cell[aria-checked='true'] :global(.ic) { color: var(--h); }
  .cell:active { transform: scale(.94); }
  .cell span { line-height: 1.2; }
</style>
