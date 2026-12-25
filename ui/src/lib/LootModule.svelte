<script lang="ts">
  import type { AppState } from '../api'
  import data from '../data/butin.json'
  import CopyName, { toast } from './CopyName.svelte'
  import Frame from './Frame.svelte'
  import { itemPage, monsterPage, openSite } from './links'
  import { onTarget } from './live.svelte'
  import { fold } from './world'

  let { state: app }: { state: AppState } = $props()
  type Row = [number, string, [number, number, number, number][], number[]]
  const items = (data.items as Row[]).map((row) => ({ row, name: fold(row[1]) }))
  const monsters = data.monsters as unknown as Record<string, [string, number, number, number[]]>
  let query = $state('')
  let picked = $state.raw<Row | null>(null)
  let found = $derived.by(() => {
    const q = fold(query)
    if (!q) return null
    const words = q.split(' ')
    return items.filter((i) => words.every((w) => i.name.includes(w)))
      .sort((a, b) => Number(!a.name.startsWith(q)) - Number(!b.name.startsWith(q)) || a.name.length - b.name.length)
      .slice(0, 12).map((i) => i.row)
  })
  const percent = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 })
  const rate = (low: number, high: number) => (low === high ? percent.format(high) : `${percent.format(low)} à ${percent.format(high)}`)
  const zones = (list: number[]) => list.map((z) => data.zones[z]).join(', ')
  onTarget((id) => { const row = items.find((i) => String(i.row[0]) === id)?.row; if (row) open(row) })
  function open(row: Row) { picked = row; query = '' }
</script>

<Frame title="Butin" state={app} pinned={app.settings.panels.loot.pinned}>
  <input type="search" aria-label="Chercher une ressource" placeholder="Chercher une ressource" autocomplete="off" bind:value={query}
    onkeydown={(e) => e.key === 'Enter' && found?.[0] && open(found[0])} />
  {#if found}
    {#each found as row (row[0])}<button class="row result link" onclick={() => open(row)}>{row[1]}</button>
    {:else}<p class="mut">Aucun monstre ni zone de récolte connu pour cet objet. Il se fabrique peut-être, ou vient d'une quête.</p>{/each}
  {:else if picked}
    <h2><CopyName name={picked[1]} /></h2>
    <button class="small-link" onclick={() => openSite(itemPage(picked![0]))}>Fiche DofusDB</button>
    {#if picked[3].length}<h3>À récolter</h3><p>{zones(picked[3])}</p>{/if}
    {#if picked[2].length}
      <h3>Sur les monstres, à 100 de prospection</h3>
      {#each picked[2].slice(0, 40) as [id, low, high, condition] (id)}
        {let m = $derived(monsters[id])}
        <div class="row"><span class="grow text"><button class="link" title="Fiche DofusDB" onclick={() => openSite(monsterPage(id))}>{m[0]}</button><span class="mut">, niv. {m[1] === m[2] ? m[1] : `${m[1]} à ${m[2]}`}</span><br />
            <span class="mut">{zones(m[3]) || 'zone inconnue'}{condition ? '. Sous condition (quête, événement…)' : ''}</span></span>
          <span class="num">{rate(low, high)} %</span></div>
      {/each}
      {#if picked[2].length > 40}<p class="mut">Les 40 meilleurs taux sur {picked[2].length} monstres</p>{/if}
    {/if}
  {:else}<p class="mut">Cherche un ingrédient pour savoir quels monstres le donnent, ou où le récolter.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  h2 { margin: 8px 0 0; font-size: 18px; }
  p { margin: 4px 0; }
  .result { width: 100%; }
  .text { padding: 5px 0; }
</style>
