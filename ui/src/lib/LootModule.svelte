<script lang="ts">
  import type { AppState } from '../api'
  import data from '../data/butin.json'
  import CopyName, { toast } from './CopyName.svelte'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import Frame from './Frame.svelte'
  import ItemPic from './ItemPic.svelte'
  import Line from './Line.svelte'
  import { itemPage, monsterPage, openSite } from './links'
  import { onTarget } from './live.svelte'
  import { fold } from './world'

  let { state: app }: { state: AppState } = $props()
  type Row = [number, string, [number, number, number, number][], number[]]
  const items = (data.items as Row[]).map((row) => ({ row, name: fold(row[1]) }))
  const monsters = data.monsters as unknown as Record<string, [string, number, number, number[]]>
  let query = $state('')
  let opened = $state<string | number | null>(null)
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

<Frame title="Butin" state={app} pinned={app.settings.panels.loot.pinned}
  help="Taux à 100 de prospection, le meilleur d'abord. « condition » : quête, événement ou autre.">
  <input type="search" aria-label="Chercher une ressource" placeholder="Chercher une ressource" autocomplete="off" bind:value={query}
    onkeydown={(e) => e.key === 'Enter' && found?.[0] && open(found[0])} />
  {#if found}
    <div class="list">{#each found as row (row[0])}<button class="row go" onclick={() => open(row)}><ItemPic id={row[0]} /><span class="grow">{row[1]}</span></button>
      {:else}<p class="empty"><b>Aucune source connue</b></p>{/each}</div>
  {:else if picked}
    <div class="head"><ItemPic id={picked[0]} size={36} /><h2><CopyName name={picked[1]} /></h2><button class="small-link" onclick={() => openSite(itemPage(picked![0]))}>DofusDB</button></div>
    {#if picked[3].length}<h3>À récolter</h3><p>{zones(picked[3])}</p>{/if}
    {#if picked[2].length}
      <h3>Monstres, à 100 de prospection</h3>
      <Few list={picked[2].slice(0, 40)} by={(r) => r[0]}>
        {#snippet children([id, low, high, condition])}
          {let m = $derived(monsters[id])}
          <Line key={id} bind:opened name={m[0]} value={`${rate(low, high)} %`} good tag={condition ? 'condition' : null} line={zones(m[3]) || 'zone inconnue'}>
            <Facts list={[['Niveau', m[1] === m[2] ? String(m[1]) : `${m[1]} à ${m[2]}`], ['Zones', zones(m[3])], ['Condition', condition ? 'quête, événement ou autre' : '']]} />
            <div class="do"><button class="btn" onclick={() => openSite(monsterPage(id))}>DofusDB</button></div>
          </Line>
        {/snippet}
      </Few>
    {/if}
  {:else}<p class="empty"><b>Cherche un ingrédient</b></p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  .head { align-items: center; margin-top: 8px; }
</style>
