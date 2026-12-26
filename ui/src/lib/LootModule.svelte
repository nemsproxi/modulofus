<script lang="ts">
  import type { AppState } from '../api'
  import data from '../data/butin.json'
  import CopyName, { toast } from './CopyName.svelte'
  import Frame from './Frame.svelte'
  import ItemPic from './ItemPic.svelte'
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
    <div class="list">{#each found as row (row[0])}<button class="row go" onclick={() => open(row)}><ItemPic id={row[0]} /><span class="grow">{row[1]}</span></button>
      {:else}<p class="empty"><b>Rien trouvé</b>Aucun monstre ni zone de récolte connu pour cet objet. Il se fabrique peut-être, ou vient d'une quête.</p>{/each}</div>
  {:else if picked}
    <div class="head"><ItemPic id={picked[0]} size={36} /><h2><CopyName name={picked[1]} /></h2><button class="small-link" onclick={() => openSite(itemPage(picked![0]))}>Fiche DofusDB</button></div>
    {#if picked[3].length}<h3>À récolter</h3><p>{zones(picked[3])}</p>{/if}
    {#if picked[2].length}
      <h3>Sur les monstres, à 100 de prospection</h3>
      <div class="list">
        {#each picked[2].slice(0, 40) as [id, low, high, condition] (id)}
          {let m = $derived(monsters[id])}
          <button class="row go" title="Fiche DofusDB" onclick={() => openSite(monsterPage(id))}><span class="grow text">{m[0]}<span class="mut">, niv. {m[1] === m[2] ? m[1] : `${m[1]} à ${m[2]}`}</span><br />
              <span class="mut">{zones(m[3]) || 'zone inconnue'}{condition ? '. Sous condition (quête, événement…)' : ''}</span></span>
            <b class="num">{rate(low, high)} %</b></button>
        {/each}
      </div>
      {#if picked[2].length > 40}<p class="mut">Les 40 meilleurs taux sur {picked[2].length} monstres</p>{/if}
    {/if}
  {:else}<p class="empty"><b>Cherche un ingrédient</b>Tu verras quels monstres le donnent, et où le récolter.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  .head { align-items: center; margin-top: 8px; }
  .text { padding: 4px 0; line-height: 1.3; }
  .row b { color: var(--ac); font-size: 16px; font-weight: 600; }
</style>
