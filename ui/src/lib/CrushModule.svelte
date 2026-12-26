<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Crushed, CrushRunes, Item, Owned } from '../workshop'
  import { doubt } from './coef'
  import CopyName, { toast } from './CopyName.svelte'
  import CrushRow from './CrushRow.svelte'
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

<Frame title="Brisage" state={app} pinned={app.settings.panels.crush.pinned}>
  <div role="tablist" class="tabs">
    {#each Object.entries(tabs) as [id, name] (id)}
      <button role="tab" aria-selected={tab === id} onclick={() => show(id as keyof typeof tabs)}>{name}</button>
    {/each}
  </div>

  {#if tab === 'owned' && list}
    <div class="list">
      {#each list as c, i (i)}<CrushRow {c} sale {open} />
      {:else}{#if !elsewhere}<p class="empty"><b>Aucun équipement vu</b>Avec l'écoute réseau, ouvre l'HDV : tes équipements arrivent ici avec leurs vrais jets.</p>{/if}{/each}
    </div>
    {#if elsewhere}<p class="mut">Sans tes personnages d'un autre serveur</p>{:else if !list.length}<ListenHelp state={app} />{/if}
    {#if list.length}<p class="mut">Ce que rapportent les runes, après taxe, de plus que la vente de l'objet.{list.some((c) => c.trust === 'old') ? " ≈ : coefficient de plus d'un jour, brise un seul objet pour vérifier." : ''}</p>{/if}
  {:else if tab === 'ranking' && list}
    <div class="list">
      {#each list as c (c.item.id)}<CrushRow {c} {open} />
      {:else}<p class="empty"><b>Pas encore assez de prix</b>Il faut le prix de quelques runes et de quelques objets : ils se relèvent quand tu ouvres l'HDV.</p>{/each}
    </div>
    {#if list.length}<p class="mut">À acheter ou à fabriquer pour les briser, avec des jets moyens. « dès 80 % » : rentable à partir de ce coefficient.</p>{/if}
  {:else if tab === 'sheet'}
    <input type="search" aria-label="Chercher un équipement" placeholder="Chercher un équipement" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found[0] && open(found[0].id)} />
    {#if query.trim()}
      <div class="list">{#each found as item (item.id)}<button class="row go" onclick={() => open(item.id)}><ItemPic icon={item.icon} /><span class="grow">{item.name}</span><span class="mut">niv. {item.level}</span></button>
        {:else}<p class="empty"><b>Aucun équipement trouvé</b>Seuls les équipements se brisent.</p>{/each}</div>
    {:else if sheet}
      <div class="head"><ItemPic icon={sheet.item.icon} size={36} /><h2><CopyName name={sheet.item.name} /></h2></div>
      <div class="row"><span class="grow">Coefficient (%)<br /><span class="mut">{sheet.coef ? `relevé ${ago(sheet.coef.at)}${doubt(sheet) ? `, ${doubt(sheet)}` : ''}` : 'inconnu, calcul à 100 %'}</span></span>
        <Field label="Coefficient (%)" mode="decimal" placeholder="?" value={sheet.coef ? String(sheet.coef.value).replace('.', ',') : ''} commit={coef} /></div>
      <div class="tiles">
        {#if sheet.focus}<div><span>Avec focus</span><b>{kamas(sheet.best)}</b></div>{/if}
        <div><span>Sans focus</span><b>{kamas(sheet.plain)}</b></div>
        <div><span>L'objet coûte</span><b>{sheet.cost === null ? 'prix ?' : kamas(sheet.cost)}</b></div>
      </div>
      {#if sheet.profit !== null}<p class="grand">Gain{#key sheet.profit}<b class="num bump">{sheet.trust === 'old' ? '≈ ' : ''}{signed(sheet.profit)} kamas</b>{/key}</p>{/if}
      {#if sheet.breakEven !== null}<p>Rentable à partir de <b>{percent(sheet.breakEven)}</b></p>{/if}
      {#if sheet.missing}<p class="warn">{plural(sheet.missing, 'rune')} sans prix : le vrai résultat est plus haut</p>{/if}
      <h3>Selon le focus choisi</h3>
      {#each whole ? lines : lines.slice(0, 4) as l (l.name)}
        <div class="rune"><span class="grow">{l.name}{#if l.name === sheet.focus}<span class="tag best">à choisir</span>{/if}<br />
            <span class="mut">{runes(l.focused)} {l.rune}, {runes(l.quantity)} sans focus</span></span>
          <span class={['num', { warn: l.value === null }]}>{l.value === null ? 'prix ?' : kamas(l.value)}</span></div>
      {/each}
      {#if lines.length > 4 && !whole}<button class="more" onclick={() => (whole = true)}>Voir les {lines.length} focus</button>{/if}
      <p class="mut">Estimation avec des jets moyens. Le coefficient baisse à chaque brisage, et bouge en quelques heures : après un jour il est compté à 100 % au plus, après une semaine il est oublié.</p>
    {:else if selected !== null}<p class="empty"><b>Cet objet ne se brise pas</b>Cherches-en un autre.</p>
    {:else}<p class="empty"><b>Cherche un équipement</b>Tu verras ses runes, le focus à choisir et ce qu'il rapporte. Son coefficient se retient tout seul quand tu le brises, si l'écoute réseau est active.</p>{/if}
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {:else if tab === 'runes' && info}
    <h3>Fusionner 3 runes en 1</h3>
    <div class="list">
      {#each info.fusions as f (f.to)}
        <div class="rune"><span class="grow">{f.to}<br /><span class="mut">3 {f.from} : {kamas(f.cost)}, vendue {kamas(f.value)}</span></span>
          <b class={['num', { gain: f.gain > 0 }]}>{signed(f.gain)}</b></div>
      {:else}<p class="empty"><b>Pas encore de fusion à comparer</b>Il manque le prix des petites et des grandes runes.</p>{/each}
    </div>
    {#if info.unpriced.length}
      <h3>Prix à voir en HDV</h3>
      <p class="names">{#each info.unpriced.slice(0, 12) as name (name)}<CopyName {name} />{/each}</p>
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
  .names { display: flex; flex-wrap: wrap; gap: 6px 14px; }
</style>
