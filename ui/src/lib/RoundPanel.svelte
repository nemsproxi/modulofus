<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Round } from '../workshop'
  import CopyName from './CopyName.svelte'
  import Few from './Few.svelte'
  import { kamas } from './format'
  import ItemPic from './ItemPic.svelte'
  import Line from './Line.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { old } from './marks'
  import { piles, worth } from './round'

  /** Tournée en cours : l'objet dont le nom est copié, puis la suite. */
  let { round, state: app, bump }: { round: Round; state: AppState; bump: () => void } = $props()
  let now = $derived(round.legs[0])
  const run = (command: string, args = {}) => backend.invoke(command, args).then(bump)
</script>

<section aria-label="Tournée">
  {#key now.item.id}<div class="now" data-testid="round" role="status">
    <ItemPic icon={now.item.icon} size={40} />
    <span class="grow"><b><CopyName name={now.item.name} /></b><span class="mut">{piles(now)}</span></span>
    <b class="num">×{kamas(now.quantity)}</b>
  </div>{/key}
  <div class="even">
    <button class="btn" onclick={() => run('round_skip')}>Passer</button>
    <button class="btn" onclick={() => run('round_stop')}>Arrêter</button>
  </div>
  {#if !app.settings.panels.network.enabled && !app.settings.panels.screen.enabled}<ListenHelp state={app} />{/if}
  {#if round.legs.length > 1}
    <h3>{round.who ? `${round.who}, ensuite` : 'Ensuite'}</h3>
    <Few list={round.legs.slice(1)} most={5} by={(l) => l.item.id}>
      {#snippet children(l)}
        <Line icon={l.item.icon} name={l.item.name} count={`×${kamas(l.quantity)}`} value={worth(l)} marks={[old(l.old)]} run={() => run('round_take', { id: l.item.id })} />
      {/snippet}
    </Few>
  {/if}
</section>

<style>
  .now { display: flex; align-items: center; gap: 10px; margin: 4px -12px 0; padding: 12px; background: var(--h); color: var(--hink); animation: arrive .18s ease-out; }
  .now .grow { display: grid; gap: 2px; line-height: 1.25; }
  .now b { font-size: 18px; font-weight: 600; }
  .now .mut, .now :global(.pic) { color: inherit; }
  .now :global(.copy) { text-decoration-color: currentColor; }
  .now :global(.copy:hover) { color: inherit; text-decoration-style: solid; }
</style>
