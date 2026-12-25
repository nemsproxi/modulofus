<script lang="ts">
  import { backend } from '../api'
  import type { Reading, Sheet } from '../workshop'
  import { ago, kamas, parsePrice } from './format'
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

  async function save(lot: number, input: HTMLInputElement) {
    const before = current(lot)?.price ?? null
    const price = parsePrice(input.value)
    error = ''
    if (price === undefined) { error = 'Prix illisible. Exemples : 1200, 12k, 1,5m'; return }
    if (price === before) return
    try {
      await backend.invoke('craft_set_price', { id, lot, price })
      live.bump()
      saved()
    } catch (e) { error = String(e) }
  }
</script>

{#if sheet}
  <div class="editor">
    {#each fields as { lot, label } (lot)}
      {let known = $derived(current(lot))}
      <label class="row">
        <span class="grow">{label}</span>
        {#if known}<span class="mut">{ago(known.at)}</span>{/if}
        <input inputmode="decimal" autocomplete="off" aria-label={label} placeholder={lot === 0 ? 'inconnu' : 'aucune offre'} value={known ? kamas(known.price) : ''}
          onkeydown={(e) => e.key === 'Enter' && save(lot, e.currentTarget)}
          onblur={(e) => save(lot, e.currentTarget)} />
      </label>
      {#if sheet.toVerify.includes(lot)}<p class="warn">Très différent du prix précédent, à vérifier</p>{/if}
    {/each}
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
    <History readings={history} />
  </div>
{/if}

<style>
  .editor { margin: 2px 0 8px; padding: 4px 10px 8px; background: var(--bar); border-radius: 4px; }
  input { width: 104px; }
</style>
