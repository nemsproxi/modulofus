<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Crushed, CrushRunes, Item, Owned } from '../workshop'
  import { doubt } from './coef'
  import CopyName, { toast } from './CopyName.svelte'
  import CrushRow from './CrushRow.svelte'
  import Few from './Few.svelte'
  import Field from './Field.svelte'
  import { ago, kamas, percent, plural, runes, signed } from './format'
  import Frame from './Frame.svelte'
  import ItemPic from './ItemPic.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes, onTarget } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const tabs = { owned: 'Mes objets', ranking: 'À briser', sheet: 'Un objet', runes: 'Runes' }
  let tab = $state<keyof typeof tabs>('owned')
  const age = "Le coefficient bouge en quelques heures : après un jour il compte à 100 % au plus, après une semaine il est oublié."
  const help = {
    owned: `Ce que rapportent les runes, après taxe, de plus que la vente. ≈ : brise un seul objet pour vérifier. ${age}`,
    ranking: `À acheter ou à fabriquer pour les briser, avec des jets moyens. « dès 80 % » : rentable à partir de ce coefficient. ${age}`,
    sheet: `Estimation avec des jets moyens. Le coefficient se retient quand tu brises, avec l'écoute réseau, et baisse à chaque brisage. ${age}`,
    runes: '',
  }
  let list = $state.raw<Crushed[] | null>(null)
  let elsewhere = $state(false)
  let info = $state.raw<CrushRunes | null>(null)
  let query = $state('')
  let found = $state.raw<Item[]>([])
  let selected = $state<number | null>(null)
  let sheet = $state.raw<Crushed | null>(null)
  let error = $state('')

  $effect(() => {
    void live.count
    const wanted = tab
    if (wanted === 'owned') void backend.invoke<Owned>('crush_owned').then((o) => { if (wanted === tab) { list = o?.list ?? []; elsewhere = !!o?.elsewhere } })
    if (wanted === 'ranking') void backend.invoke<Crushed[]>('crush_ranking').then((l) => { if (wanted === tab) list = l ?? [] })
    if (wanted === 'runes') void backend.invoke<CrushRunes>('crush_runes').then((r) => (info = r))
  })
  $effect(() => {
    void live.count
    const id = selected
    if (id !== null) void backend.invoke<Crushed | null>('crush_sheet', { id }).then((s) => { if (id === selected) sheet = s })
  })
  /** Le meilleur focus d'abord, les prix inconnus à la fin. */
  let lines = $derived([...(sheet?.lines ?? [])].sort((a, b) => (b.value ?? -1) - (a.value ?? -1)))
  let whole = $state(false)
  $effect(() => {
    const text = query
    if (!text.trim()) { found = []; return }
    void backend.invoke<Item[]>('craft_search', { text, craftable: false }).then((r) => { if (text === query) found = (r ?? []).filter((i) => i.equipment) })
  })
  function show(name: keyof typeof tabs) { if (name !== tab) { tab = name; list = null } }
  function open(id: number) { selected = id; sheet = null; whole = false; query = ''; tab = 'sheet' }
  onTarget((id) => { if (id) open(Number(id)) })
  function coef(text: string) {
    const value = text.trim() ? Number(text.replace(',', '.').replace('%', '')) : null
    if (value !== null && !(value >= 0)) return false
    error = ''
    void backend.invoke('crush_coef', { id: selected, value }).then(live.bump, (e) => (error = String(e)))
  }
</script>

<Frame title="Brisage" state={app} pinned={app.settings.panels.crush.pinned} help={help[tab]}>
  <div role="tablist" class="tabs">
    {#each Object.entries(tabs) as [id, name] (id)}
      <button role="tab" aria-selected={tab === id} onclick={() => show(id as keyof typeof tabs)}>{name}</button>
    {/each}
  </div>

  {#if tab === 'owned' && list}
    <Few {list} most={8} by={(_, i) => i}>{#snippet children(c)}<CrushRow {c} sale {open} />{/snippet}</Few>
    {#if elsewhere}<p class="mut">Sans tes personnages d'un autre serveur</p>{:else if !list.length}<p class="empty"><b>Aucun équipement vu en HDV</b></p><ListenHelp state={app} />{/if}
  {:else if tab === 'ranking' && list}
    <Few {list} most={8} by={(c) => c.item.id}>{#snippet children(c)}<CrushRow {c} {open} />{/snippet}</Few>
    {#if !list.length}<p class="empty"><b>Pas encore assez de prix</b></p><ListenHelp state={app} />{/if}
  {:else if tab === 'sheet'}
    <input type="search" aria-label="Chercher un équipement" placeholder="Chercher un équipement" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found[0] && open(found[0].id)} />
    {#if query.trim()}
      <div class="list">{#each found as item (item.id)}<button class="row go" onclick={() => open(item.id)}><ItemPic icon={item.icon} /><span class="grow">{item.name}</span><span class="mut">niv. {item.level}</span></button>
        {:else}<p class="empty"><b>Aucun équipement trouvé</b></p>{/each}</div>
    {:else if sheet}
      <div class="head"><ItemPic icon={sheet.item.icon} size={36} /><h2><CopyName name={sheet.item.name} /></h2></div>
      <div class="row"><span class="grow">Coefficient (%)<br /><span class={sheet.coef && doubt(sheet) ? 'warn' : 'mut'}>{sheet.coef ? `${ago(sheet.coef.at)}${doubt(sheet) ? `, ${doubt(sheet)}` : ''}` : 'inconnu, compté à 100 %'}</span></span>
        <Field label="Coefficient (%)" mode="decimal" placeholder="?" value={sheet.coef ? String(sheet.coef.value).replace('.', ',') : ''} commit={coef} /></div>
      <div class="tiles">
        {#if sheet.focus}<div><span>Avec focus</span><b>{kamas(sheet.best)}</b></div>{/if}
        <div><span>Sans focus</span><b>{kamas(sheet.plain)}</b></div>
        <div><span>Coût</span><b>{sheet.cost === null ? 'prix ?' : kamas(sheet.cost)}</b></div>
      </div>
      {#if sheet.profit !== null}<p class="grand">Gain{#key sheet.profit}<b class="num bump">{sheet.trust === 'old' ? '≈ ' : ''}{signed(sheet.profit)} kamas</b>{/key}</p>{/if}
      {#if sheet.breakEven !== null}<p>Rentable dès <b>{percent(sheet.breakEven)}</b></p>{/if}
      {#if sheet.missing}<p class="warn">{plural(sheet.missing, 'rune')} sans prix, gain sous-estimé</p>{/if}
      <h3>Focus</h3>
      {#each whole ? lines : lines.slice(0, 3) as l (l.name)}
        <div class="rune"><span class="grow">{l.name}{#if l.name === sheet.focus}<span class="tag best">à choisir</span>{/if}<br />
            <span class="mut" title={`${runes(l.quantity)} sans focus`}>{runes(l.focused)} {l.rune}</span></span>
          <span class={['num', { warn: l.value === null }]}>{l.value === null ? 'prix ?' : kamas(l.value)}</span></div>
      {/each}
      {#if lines.length > 3 && !whole}<button class="more" onclick={() => (whole = true)}>Voir plus</button>{/if}
    {:else if selected !== null}<p class="empty"><b>Cet objet ne se brise pas</b></p>
    {:else}<p class="empty"><b>Cherche un équipement</b></p>{/if}
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {:else if tab === 'runes' && info}
    <h3>Fusionner 3 runes en 1</h3>
    <Few list={info.fusions} most={8} by={(f) => f.to}>
      {#snippet children(f)}
        <div class="rune"><span class="grow">{f.to}<br /><span class="mut">3 {f.from} : {kamas(f.cost)}, vendue {kamas(f.value)}</span></span>
          <b class={['num', { gain: f.gain > 0 }]}>{signed(f.gain)}</b></div>
      {/snippet}
    </Few>
    {#if !info.fusions.length}<p class="empty"><b>Pas encore assez de prix</b></p>{/if}
    {#if info.unpriced.length}
      <details><summary>Prix manquants <span class="mut">{info.unpriced.length}</span></summary>
        <p class="names">{#each info.unpriced.slice(0, 12) as name (name)}<CopyName {name} />{/each}</p></details>
    {/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .head { align-items: center; margin-top: 8px; }
  .rune { display: flex; align-items: center; gap: 10px; min-height: 42px; line-height: 1.3; }
  .rune b { font-size: 16px; font-weight: 600; }
  .best { margin-left: 6px; }
  .gain { color: var(--ac); }
  .row .warn { padding: 0; }
  .names { display: flex; flex-wrap: wrap; gap: 6px 14px; }
</style>
