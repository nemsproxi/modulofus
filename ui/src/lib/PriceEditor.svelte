<script lang="ts">
  import { backend } from '../api'
  import type { Reading, Sheet } from '../workshop'
  import { copy } from './CopyName.svelte'
  import { ago, kamas, parsePrice } from './format'
  import Field from './Field.svelte'
  import History from './History.svelte'
  import { changes } from './live.svelte'

  let { id, saved }: { id: number; saved: () => void } = $props()
  const live = changes()
  let sheet = $state.raw<Sheet | null>(null)
  let history = $state.raw<Reading[]>([])
  let error = $state('')

  $effect(() => {
    void live.count
    const wanted = id
    void Promise.all([backend.invoke<Sheet>('craft_sheet', { id: wanted }), backend.invoke<Reading[]>('craft_history', { id: wanted })])
      .then(([s, h]) => { if (wanted === id) { sheet = s; history = h ?? [] } })
  })

  let fields = $derived(sheet?.item.equipment
    ? [{ lot: 1, label: 'Offre la moins chère' }, { lot: 0, label: 'Prix moyen' }]
    : [...[1, 10, 100, 1000].map((lot) => ({ lot, label: `Lot de ${lot}` })), { lot: 0, label: "Prix moyen à l'unité" }])
  const current = (lot: number) => (lot === 0 ? sheet?.average : sheet?.offers.find((o) => o.lot === lot)) ?? null

  async function record(lot: number, price: number | null) {
    error = ''
    try {
      await backend.invoke('craft_set_price', { id, lot, price })
      live.bump()
      saved()
    } catch (e) { error = String(e) }
  }
  function save(lot: number, text: string) {
    const price = parsePrice(text)
    if (price === undefined) { error = 'Prix illisible. Exemples : 1200, 12k, 1,5m'; return 'keep' as const }
    if (price !== (current(lot)?.price ?? null)) void record(lot, price)
  }
</script>

{#if sheet}
  <div class="editor">
    {#each fields as { lot, label } (lot)}
      {let known = $derived(current(lot))}
      <div class="row">
        <span class="grow">{label}{#if known}<span class="known"><button class="mut link" aria-label={`Toujours ce prix : ${label}`} title="Toujours ce prix : cliquer pour le confirmer"
              onclick={() => record(lot, known.price)}>{ago(known.at)}{known.shared ? ', autre joueur' : ''}</button>
            {#if lot > 0 && known.price > 1}<button class="small-link" aria-label={`Copier 1 kama de moins : ${label}`} title="Copier 1 kama de moins" onclick={() => copy(String(known.price - 1))}>Copier {kamas(known.price - 1)}</button>{/if}</span>{/if}</span>
        <span class="wide"><Field {label} small={false} mode="decimal" placeholder={lot === 0 ? 'inconnu' : 'aucune offre'} value={known ? kamas(known.price) : ''}
          commit={(text) => save(lot, text)} /></span>
      </div>
      {#if sheet.toVerify.includes(lot)}<p class="warn">Très différent des prix précédents : corrige-le, ou clique sur sa date pour le confirmer</p>{/if}
    {/each}
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
    <History readings={history} />
  </div>
{/if}

<style>
  .editor { margin: 2px 0 8px; padding: 4px 10px 8px; background: var(--field); }
  .known { display: flex; flex-wrap: wrap; gap: 0 10px; line-height: 1.3; }
  .wide { width: 104px; flex: none; }
  .wide :global(input) { width: 100%; }
</style>
