<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Crushed, CrushRunes, Item } from '../workshop'
  import { doubt } from './coef'
  import CopyName, { toast } from './CopyName.svelte'
  import CrushRow from './CrushRow.svelte'
  import Field from './Field.svelte'
  import { ago, kamas, percent, plural, runes, signed } from './format'
  import Frame from './Frame.svelte'
  import { changes, onTarget } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const tabs = { owned: 'Mes objets', ranking: 'À briser', sheet: 'Un objet', runes: 'Runes' }
  let tab = $state<keyof typeof tabs>('owned')
  let list = $state.raw<Crushed[] | null>(null)
  let info = $state.raw<CrushRunes | null>(null)
  let query = $state('')
  let found = $state.raw<Item[]>([])
  let selected = $state<number | null>(null)
  let sheet = $state.raw<Crushed | null>(null)
  let error = $state('')

  $effect(() => {
    void live.count
    const wanted = tab
    if (wanted === 'owned' || wanted === 'ranking') void backend.invoke<Crushed[]>(`crush_${wanted}`).then((l) => { if (wanted === tab) list = l ?? [] })
    if (wanted === 'runes') void backend.invoke<CrushRunes>('crush_runes').then((r) => (info = r))
  })
  $effect(() => {
    void live.count
    const id = selected
    if (id !== null) void backend.invoke<Crushed | null>('crush_sheet', { id }).then((s) => { if (id === selected) sheet = s })
  })
  $effect(() => {
    const text = query
    if (!text.trim()) { found = []; return }
    void backend.invoke<Item[]>('craft_search', { text, craftable: false }).then((r) => { if (text === query) found = (r ?? []).filter((i) => i.equipment) })
  })
  function show(name: keyof typeof tabs) { if (name !== tab) { tab = name; list = null } }
  function open(id: number) { selected = id; sheet = null; query = ''; tab = 'sheet' }
  onTarget((id) => { if (id) open(Number(id)) })
  function coef(text: string) {
    const value = text.trim() ? Number(text.replace(',', '.').replace('%', '')) : null
    if (value !== null && !(value >= 0)) return false
    error = ''
    void backend.invoke('crush_coef', { id: selected, value }).then(live.bump, (e) => (error = String(e)))
  }
</script>

<Frame title="Brisage" state={app} pinned={app.settings.panels.crush.pinned}>
  <div role="tablist" class="tabs">
    {#each Object.entries(tabs) as [id, name] (id)}
      <button role="tab" aria-selected={tab === id} onclick={() => show(id as keyof typeof tabs)}>{name}</button>
    {/each}
  </div>

  {#if tab === 'owned' && list}
    {#each list as c, i (i)}<CrushRow {c} sale {open} />
    {:else}<p class="mut">Active Écoute réseau, puis ouvre l'HDV : tes équipements arrivent ici avec leurs vrais jets.</p>{/each}
    {#if list.length}<p class="mut">Runes après taxe, comparées à la vente de l'objet.{list.some((c) => c.trust === 'old') ? " ≈ : coefficient de plus d'un jour, brise un seul objet pour vérifier." : ''}</p>{/if}
  {:else if tab === 'ranking' && list}
    {#each list as c (c.item.id)}<CrushRow {c} {open} />
    {:else}<p class="mut">Il faut le prix de quelques runes et de quelques objets : ils se relèvent quand tu ouvres l'HDV.</p>{/each}
    {#if list.length}<p class="mut">Objets à acheter ou fabriquer pour les briser, avec des jets moyens. « dès 80 % » : rentable à partir de ce coefficient.</p>{/if}
  {:else if tab === 'sheet'}
    <input type="search" aria-label="Chercher un équipement" placeholder="Chercher un équipement" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found[0] && open(found[0].id)} />
    {#if query.trim()}
      {#each found as item (item.id)}<button class="row result link" onclick={() => open(item.id)}><span class="grow">{item.name}</span><span class="mut">niv. {item.level}</span></button>
      {:else}<p class="mut">Aucun équipement trouvé</p>{/each}
    {:else if sheet}
      <h2><CopyName name={sheet.item.name} /></h2>
      <div class="row"><span class="grow">Coefficient (%)<br /><span class="mut">{sheet.coef ? `relevé ${ago(sheet.coef.at)}${doubt(sheet) ? `, ${doubt(sheet)}` : ''}` : 'inconnu, calcul à 100 %'}</span></span>
        <Field label="Coefficient (%)" mode="decimal" placeholder="?" value={sheet.coef ? String(sheet.coef.value).replace('.', ',') : ''} commit={coef} /></div>
      {#each sheet.lines as l (l.name)}
        <div class="row"><span class="grow text">{l.name}{#if l.name === sheet.focus}<span class="tag best">à choisir</span>{/if}<br />
            <span class="mut">{runes(l.quantity)} {l.rune}, {runes(l.focused)} avec le focus</span></span>
          <span class={['num', { warn: l.value === null }]}>{l.value === null ? 'prix ?' : kamas(l.value)}</span></div>
      {/each}
      <div class="row"><span class="grow">Sans focus</span><span class="num">{kamas(sheet.plain)}</span></div>
      <div class="row"><span class="grow">Coût de l'objet</span><span class="num">{sheet.cost === null ? 'inconnu' : kamas(sheet.cost)}</span></div>
      {#if sheet.profit !== null}<p class="sum"><b>Gain par brisage</b><b class="num">{sheet.trust === 'old' ? '≈ ' : ''}{signed(sheet.profit)} kamas</b></p>{/if}
      {#if sheet.breakEven !== null}<p>Rentable à partir de <b>{percent(sheet.breakEven)}</b></p>{/if}
      {#if sheet.missing}<p class="warn">{plural(sheet.missing, 'rune')} sans prix : le vrai résultat est plus haut</p>{/if}
      <p class="mut">Estimation avec des jets moyens. Le coefficient baisse à chaque brisage, et bouge en quelques heures : après un jour il est compté à 100 % au plus, après une semaine il est oublié.</p>
    {:else if selected !== null}<p class="mut">Cet objet ne se brise pas.</p>
    {:else}<p class="mut">Le coefficient d'un objet se retient tout seul quand tu le brises, si l'écoute réseau est active.</p>{/if}
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {:else if tab === 'runes' && info}
    {#if info.unpriced.length}
      <h3>Prix à voir en HDV</h3>
      <p class="names">{#each info.unpriced.slice(0, 12) as name (name)}<CopyName {name} />{/each}</p>
    {/if}
    <h3>Fusionner 3 runes en 1</h3>
    {#each info.fusions as f (f.to)}
      <div class="row"><span class="grow text">{f.to}<br /><span class="mut">3 {f.from} : {kamas(f.cost)}, vendue {kamas(f.value)}</span></span>
        <span class={['num', { gain: f.gain > 0 }]}>{signed(f.gain)}</span></div>
    {:else}<p class="mut">Il manque le prix des petites et des grandes runes.</p>{/each}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  h2 { margin: 8px 0 0; font-size: 18px; }
  p { margin: 6px 0; }
  .result { width: 100%; }
  .text { padding: 4px 0; }
  .best { margin-left: 6px; }
  .gain { color: var(--ac); }
  .names { display: flex; flex-wrap: wrap; gap: 4px 14px; }
</style>
