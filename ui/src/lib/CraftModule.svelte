<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { backend, type AppState } from '../api'
  import { type After, rounds } from './after.svelte'
  import type { Change, Draft, Item, Prefs, Review, Round, Sheet, Shopping } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import CostHint from './CostHint.svelte'
  import Field from './Field.svelte'
  import Few from './Few.svelte'
  import Flags from './Flags.svelte'
  import { kamas, parseCount, signed } from './format'
  import Frame from './Frame.svelte'
  import { ago, plural } from './format'
  import AllCraftsView from './AllCraftsView.svelte'
  import GatherList from './GatherList.svelte'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'
  import Line from './Line.svelte'
  import { changes, onSeen, onTarget } from './live.svelte'
  import { old } from './marks'
  import NextStep from './NextStep.svelte'
  import PasteList from './PasteList.svelte'
  import PrefsView from './PrefsView.svelte'
  import PriceEditor from './PriceEditor.svelte'
  import { readKept } from './kept'
  import RoundPanel from './RoundPanel.svelte'
  import SheetView from './SheetView.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const tabs = { sheet: 'Fiche', ranking: 'Classement', shopping: 'Courses', review: 'Prix', prefs: 'Calcul' }
  let tab = $state<keyof typeof tabs>('sheet')
  const help = {
    sheet: "Clique sur un prix pour le corriger ou voir son détail, sur un nom pour le copier. ≈ : prix moyen, faute d'offre vue. L'étoile suit l'objet.",
    ranking: "Bénéfice après taxe. « Suivis » : les objets marqués d'une étoile. ≈ : d'après un prix moyen.",
    shopping: "Ajoute des objets depuis leur fiche, avec « Aux courses », ou colle une liste dans Objectif. Les prix tiennent compte des lots. À rassembler : ce que tes personnages ont déjà, et chez qui. Faire les courses : le nom à chercher est copié, et ton achat fait passer au suivant. Un objet fabriqué quitte la liste à ta prochaine ouverture de l'HDV.",
    review: "Les prix dont dépendent tes objets suivis, tes courses, les meilleurs crafts du moment et ton stock. Revoir les prix : le nom est copié, colle-le dans l'HDV et ouvre l'objet. Son prix se lit tout seul et le nom suivant est copié. ≈ : seul le prix moyen est connu.",
    prefs: "« Mes métiers » n'utilise que les sous-crafts que tu peux faire.",
  }
  let query = $state('')
  let resources = $state(false)
  let found = $state.raw<Item[] | null>(null)
  let selected = $state<number | null>(null)
  let prefs = $state.raw<Prefs | null>(null)
  let ranking = $state.raw<Sheet[]>([])
  let shopping = $state.raw<Shopping | null>(null)
  const pasting = $state<Draft>({ open: false, text: '', gone: [] })
  const tour = rounds('check', () => app)
  let round = $derived(tour.round)
  let review = $state.raw<Review[] | null>(null)
  const selling: After = { done: 'Tout est fabriqué', name: 'Faire les ventes', icon: 'play', run: async () => {
    try { await backend.invoke('round_sell', { kept: readKept() }) } catch (e) { throw String(e).startsWith('Rien à vendre') ? "Ouvre l'HDV d'abord : ton stock s'y met à jour" : e }
    // C'est la suite : il n'y a plus rien à défaire, ni à proposer.
    emptied = null
    await clear('forget')
    await backend.invoke('open_on', { id: 'stock', target: '' })
  } }
  let everything = $state(false)
  const reasons = { missing: 'prix ?', suspicious: 'à vérifier', average: '≈', shared: 'vu par un autre', old: 'ancien' }

  $effect(() => {
    void live.count
    void backend.invoke<Prefs>('craft_prefs').then((p) => (prefs = p))
    if (tab === 'ranking') void backend.invoke<Sheet[]>('craft_ranking').then((r) => (ranking = r))
    if (tab === 'review') void backend.invoke<Review[]>('craft_review').then((r) => (review = r))
    if (tab === 'shopping') void backend.invoke<Shopping>('craft_shopping').then((s) => (shopping = s))
    if (tab === 'shopping' || tab === 'review') {
      void backend.invoke<Round | null>('round_get').then((r) => tour.follow(r ?? null))
    }
  })
  $effect(() => {
    const [text, craftable] = [query, !resources]
    if (!text.trim()) { found = null; return }
    void backend.invoke<Item[]>('craft_search', { text, craftable }).then((r) => { if (text === query) found = r })
  })

  function open(id: number) { selected = id; query = ''; tab = 'sheet' }
  /** Un objet, ou le nom d'un onglet. */
  onTarget((target) => { if (target in tabs) tab = target as keyof typeof tabs; else if (Number(target)) open(Number(target)) })
  // La fiche suit l'objet survolé en jeu, sauf si le joueur est en train d'écrire ici.
  onSeen((id) => { if (tab === 'sheet' && !query && !document.activeElement?.matches('input, select')) selected = id })
  function set(command: string, id: number, text: string) {
    const quantity = parseCount(text)
    if (quantity === null) return false
    void backend.invoke(command, { id, quantity }).then(live.bump)
  }
  /** Vidé à l'instant : quelques secondes pour revenir en arrière. */
  let emptied = $state.raw<{ said: string; back: Change } | null>(null)
  let soon: ReturnType<typeof setTimeout> | undefined
  onDestroy(() => clearTimeout(soon))
  function empty(what: 'basket' | 'made' | 'stock') {
    emptied = what === 'made' ? { said: 'Liste terminée', back: 'unmake' }
      : what === 'basket' ? { said: 'Liste vidée', back: { restoreBasket: Object.fromEntries(shopping!.basket.map((b) => [b.item.id, b.quantity])) } }
        : { said: 'Stock vidé', back: { restoreStock: shopping!.stock } }
    clearTimeout(soon)
    soon = setTimeout(() => (emptied = null), 10_000)
    void clear(what === 'stock' ? 'clearStock' : what === 'made' ? 'made' : 'clearBasket')
  }
  const clear = (change: Change) => backend.invoke('craft_change', { change }).then(live.bump)
  /** Ce que « J'ai tout acheté » vient de changer, pour revenir en arrière. */
  let bought = $state.raw<{ id: number; before: number; after: number }[]>([])
  // Un stock corrigé depuis, à la main ou par le jeu, ne doit pas être écrasé.
  let undoable = $derived(bought.length > 0 && bought.every((b) => shopping?.stock[b.id] === b.after))
  async function setStock(list: { id: number; quantity: number }[]) {
    for (const line of list) await backend.invoke('craft_set_stock', line)
    live.bump()
  }
  function haveAll() {
    bought = shopping!.buy.map(({ item, quantity: n }) => ({ id: item.id, before: shopping!.stock[item.id] ?? 0, after: (shopping!.stock[item.id] ?? 0) + n }))
    void setStock(bought.map((b) => ({ id: b.id, quantity: b.after })))
  }
  function undo() {
    void setStock(bought.map((b) => ({ id: b.id, quantity: b.before })))
    bought = []
  }
  let cheaper = $derived(shopping?.basket.some((b) => b.saving && !b.buying))
  let percent = $state(false)
  let sorted = $derived(percent ? [...ranking].sort((a, b) => (b.margin ?? -Infinity) - (a.margin ?? -Infinity)) : ranking)
  let editing = $state<number | null>(null)
  /** Reste affiché même quand son prix, une fois saisi, le fait sortir de la liste. */
  let edited = $state.raw<Item | null>(null)
</script>

{#snippet quantity(command: string, label: string, id: number, value: number)}
  <Field {label} value={value ? String(value) : ''} commit={(text) => set(command, id, text)} />
{/snippet}

<Frame title="Prix & craft" state={app} pinned={app.settings.panels.craft.pinned} help={help[tab]}>
  <div role="tablist" class="tabs">
    {#each Object.entries(tabs) as [id, name] (id)}
      <button role="tab" title={id === 'review' ? 'Prix à revoir' : undefined} aria-selected={tab === id} onclick={() => (tab = id as keyof typeof tabs)}>{name}</button>
    {/each}
  </div>

  {#if tab === 'sheet'}
    <input type="search" placeholder="Chercher un objet" aria-label="Chercher un objet" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found?.[0] && open(found[0].id)} />
    {#if found}
      <label class="row"><span class="grow mut">Avec les ressources</span><input type="checkbox" bind:checked={resources} /></label>
      <div class="list">
        {#each found as item (item.id)}
          <button class="row go" onclick={() => open(item.id)}><ItemPic icon={item.icon} /><span class="grow">{item.name}</span><span class="mut">niv. {item.level}</span></button>
        {:else}<p class="empty"><b>Aucun objet trouvé</b></p>{/each}
      </div>
    {:else if selected !== null}
      {#key selected}<SheetView id={selected} oldAfter={prefs?.oldAfter ?? 24} />{/key}
    {:else}<p class="empty"><b>Survole un objet dans Dofus</b></p>{/if}
  {:else if tab === 'ranking'}
    <div class="pick" role="radiogroup" aria-label="Objets classés">
      <label><input type="radio" name="scope" checked={!everything} onchange={() => (everything = false)} />Suivis</label>
      <label><input type="radio" name="scope" checked={everything} onchange={() => (everything = true)} />Tous</label>
    </div>
    {#if everything}<AllCraftsView state={app} {open} />{:else}
    {#if ranking.length}
      <div class="head"><h3>Bénéfice</h3>
        <div class="pick unit" role="radiogroup" aria-label="Trier">
          <label><input type="radio" name="sort" aria-label="En kamas" checked={!percent} onchange={() => (percent = false)} />Kamas</label>
          <label><input type="radio" name="sort" aria-label="En %" checked={percent} onchange={() => (percent = true)} />%</label>
        </div></div>
    {/if}
    <Few list={sorted} most={8} by={(s) => s.item.id}>
      {#snippet children(s)}
        <Line icon={s.item.icon} name={s.item.name} run={() => open(s.item.id)} good={(s.profit ?? 0) > 0}
          tag={s.profit !== null && (s.craft.suspicious || s.priceSuspicious) && 'à vérifier'} marks={[old(s.profit !== null && (s.craft.old || s.priceOld))]}
          value={s.profit === null ? '' : `${s.craft.estimated || s.priceEstimated ? '≈ ' : ''}${percent && s.margin !== null ? `${signed(Math.round(s.margin / 100))} %` : signed(s.profit)}`}
          line={s.profit !== null ? '' : s.decision === 'noPrice' ? 'prix HDV ?' : 'prix manquants'} />
      {/snippet}
    </Few>
    {#if !sorted.length}<p class="empty"><b>Aucun objet suivi</b></p>{/if}
    {/if}
  {:else if tab === 'review' && round?.kind === 'check'}<RoundPanel {round} state={app} bump={live.bump} />
  {:else if tab === 'review' && review}
    {#if tour.next}<NextStep next={tour.next} />{/if}
    {#if review.length}<button class="btn main" onclick={() => backend.invoke('round_check').then(live.bump)}><Icon name="play" />Revoir les prix</button>{/if}
    {#if edited}
      <div class="head"><h2><CopyName name={edited.name} /></h2><button class="btn" onclick={() => (edited = null)}>Terminé</button></div>
      {#key edited.id}<PriceEditor id={edited.id} saved={live.bump} />{/key}
    {/if}
    <Few list={review.filter((r) => r.item.id !== edited?.id)} most={8} by={(r) => r.item.id}>
      {#snippet children({ item, reason, uses, at })}
        <div class="row"><ItemPic icon={item.icon} /><span class="grow"><CopyName name={item.name} /></span>
          <button class="price old" aria-label={`Prix de ${item.name}`} title={[at && ago(at), `utile à ${plural(uses, 'objet')}`].filter(Boolean).join(', ')} onclick={() => (edited = item)}>{reasons[reason]}</button></div>
      {/snippet}
    </Few>
    {#if !review.length && !edited}<p class="empty"><b>Rien à revoir</b></p>{/if}
  {:else if tab === 'shopping' && round?.kind === 'buy'}<RoundPanel {round} state={app} bump={live.bump} />
  {:else if tab === 'shopping' && shopping}
    {#if shopping.seen}<p class="mut seen" role="status"><span class="cut">Fabriqué : {shopping.made.map((m) => `${m.item.name} ×${kamas(m.quantity)}`).join(', ')}</span><button class="small-link" onclick={() => clear('unmake')}>Annuler</button></p>{/if}
    {#if shopping.basket.length}
      {#if shopping.buy.length}
        <p class="sum" data-testid="shopping-total"><b>Total</b>{#key shopping.total}<b class="num bump">{shopping.estimated ? '≈ ' : ''}{kamas(shopping.total)} kamas</b>{/key}</p>
        <button class="btn main" onclick={() => backend.invoke('round_buy').then(live.bump)}><Icon name="play" />Faire les courses</button>
        {#if shopping.missing}<p class="warn">Il manque {shopping.missing} prix</p>{/if}
        <Flags suspicious={shopping.suspicious} estimated={shopping.estimated} old={shopping.old} oldAfter={prefs?.oldAfter ?? 24} />
      {:else}
        <p class="sum"><b>Tu as tout</b></p>
        {#if !shopping.craft.length}<button class="btn main" onclick={() => empty('made')}><Icon name="check" />Terminé</button>{/if}
      {/if}
      <details name="courses" open={untrack(() => pasting.open)}><summary>Objectif <span class="mut cut">{shopping.basket.map((b) => `${b.item.name} ×${kamas(b.quantity)}`).join(', ')}</span>{#if cheaper}<span class="tag soft" title="Au moins un objet coûte moins cher tout fait">moins cher en HDV</span>{/if}</summary>
      {#each shopping.basket as { item, quantity: n, buying, buyPrice, saving } (item.id)}
        <div class="buy"><ItemPic icon={item.icon} size={22} /><button class="link" onclick={() => open(item.id)}>{item.name}</button><span></span><span class="own">{@render quantity('craft_set_basket', `Quantité : ${item.name}`, item.id, n)}</span>
        {#if buying}<p class="mut">Acheté <button class="small-link" onclick={() => clear({ force: { item: item.id, way: null } })}>Le fabriquer</button></p>
        {:else if buyPrice !== null}<p class={saving ? 'warn' : 'mut'}>{saving ? `Acheter : ${kamas(saving)} de moins` : `HDV : ${kamas(buyPrice)}`} <button class="small-link" onclick={() => clear({ force: { item: item.id, way: 'buy' } })}>L'acheter</button></p>{/if}</div>
      {/each}
      <PasteList saved={live.bump} draft={pasting} /><button class="small-link" onclick={() => empty('basket')}>Vider la liste</button></details>
    {:else}{#if shopping.made.length && app.settings.panels.network.enabled}<NextStep next={selling} />{/if}<p class="empty"><b>Liste de courses vide</b></p><PasteList saved={live.bump} draft={pasting} />{/if}
    {#if shopping.basket.length}
      {#if shopping.buy.length}<details name="courses" open><summary>Manquants <span class="mut">{shopping.buy.length}</span><span class="mut own-title">Possédé</span></summary>
      <Few list={shopping.buy} by={(line) => line.item.id}>
        {#snippet children({ item, quantity: n, cost })}
          <div class="buy"><ItemPic icon={item.icon} size={22} /><span>{kamas(n)} × <CopyName name={item.name} /></span>
            <button class={['price', { none: cost.missing > 0, old: cost.old || cost.suspicious }]} aria-label={`Prix de ${item.name}`} aria-expanded={editing === item.id}
              onclick={() => (editing = editing === item.id ? null : item.id)}>{cost.missing ? 'prix ?' : `${cost.estimated ? '≈ ' : ''}${kamas(cost.total)}`}</button>
            <span class="own">{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, shopping!.stock[item.id] ?? 0)}</span>
            {#if editing === item.id}<div class="editor"><CostHint {cost} /><PriceEditor id={item.id} saved={live.bump} /></div>{/if}</div>
        {/snippet}
      </Few>
      {#if !undoable}<button class="btn wide" title="Ajoute ces quantités à ce que tu possèdes" onclick={haveAll}><Icon name="check" />J'ai tout acheté</button>{/if}
      </details>{/if}
      {#if undoable}<p class="mut" role="status">Ajouté à ton stock <button class="small-link" onclick={undo}>Annuler</button></p>{/if}
      <!-- Plus rien à acheter : c'est la suite. -->
      <GatherList next={!shopping.buy.length} />
      {#if shopping.craft.length}<details name={shopping.buy.length ? 'courses' : undefined} open={!shopping.buy.length}><summary>À fabriquer <span class="mut">{shopping.craft.length}</span></summary>
      <Few list={shopping.craft} most={5} by={(line) => line.item.id}>
        {#snippet children({ item, quantity: n, feasible })}<div class="buy"><ItemPic icon={item.icon} size={22} /><span>{kamas(n)} × <CopyName name={item.name} />
        {#if !feasible}<br /><span class="warn">métier trop bas</span>{/if}</span><span></span>
        {#if !shopping!.basket.some((l) => l.item.id === item.id)}<span class="own">{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, shopping!.stock[item.id] ?? 0)}</span>{/if}</div>{/snippet}
      </Few>
      {#if !shopping.buy.length}<button class="btn main" onclick={() => empty('made')}><Icon name="check" />J'ai tout fabriqué</button>{/if}
      </details>{/if}
    {/if}
    {#if shopping.inStock.length}
      <details name="courses"><summary>Aussi en stock <span class="mut">{shopping.inStock.length + shopping.moreStock}</span></summary>
      {#each shopping.inStock as { item, quantity: n } (item.id)}
        <div class="buy"><ItemPic icon={item.icon} size={22} /><span><CopyName name={item.name} /></span><span></span><span class="own">{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, n)}</span></div>
      {/each}
      </details>
    {/if}
    {#if emptied}<p class="end mut" role="status">{emptied.said} <button class="small-link" onclick={() => { void clear(emptied!.back); emptied = null }}>Annuler</button></p>
    {:else if Object.keys(shopping.stock).length}<p class="end"><button class="small-link" onclick={() => empty('stock')}>Vider le stock</button></p>{/if}
  {:else if tab === 'prefs' && prefs}
    <PrefsView {prefs} saved={live.bump} />
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .unit { width: 116px; margin: 4px 0; }
  .seen { display: flex; gap: 6px; }
  .seen button { flex: none; }
  .end { min-height: 20px; margin: 10px 0 0; }
  details > .small-link { display: block; margin: 2px 0 10px; }
  summary .tag { margin-left: auto; }
  .own-title { margin-left: auto; }
  details:not([open]) .own-title { display: none; }
  .buy { display: grid; grid-template-columns: 22px 1fr auto 46px; align-items: center; gap: 0 7px; min-height: var(--one); padding: 2px 0; border-bottom: 1px solid var(--line); line-height: 1.3; }
  .buy > :nth-child(2) { overflow-wrap: anywhere; }
  .buy > p { grid-column: 2 / -1; margin: 0; }
  .editor { grid-column: 1 / -1; }
  .own :global(input) { width: 100%; height: 28px; }
</style>
