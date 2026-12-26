<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Change, Item, Prefs, Review, Sheet, Shopping } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import CostHint from './CostHint.svelte'
  import Field from './Field.svelte'
  import Flags from './Flags.svelte'
  import { kamas, parseCount, signed } from './format'
  import Frame from './Frame.svelte'
  import { ago, plural } from './format'
  import AllCraftsView from './AllCraftsView.svelte'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'
  import { changes, onSeen, onTarget } from './live.svelte'
  import PasteList from './PasteList.svelte'
  import PrefsView from './PrefsView.svelte'
  import PriceEditor from './PriceEditor.svelte'
  import SheetView from './SheetView.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const tabs = { sheet: 'Fiche', ranking: 'Classement', shopping: 'Courses', review: 'À revoir', prefs: 'Calcul' }
  let tab = $state<keyof typeof tabs>('sheet')
  let query = $state('')
  let resources = $state(false)
  let found = $state.raw<Item[] | null>(null)
  let selected = $state<number | null>(null)
  let prefs = $state.raw<Prefs | null>(null)
  let ranking = $state.raw<Sheet[]>([])
  let shopping = $state.raw<Shopping | null>(null)
  let review = $state.raw<Review[] | null>(null)
  let everything = $state(false)
  const reasons = { missing: 'prix inconnu', suspicious: 'à vérifier', old: 'ancien' }

  $effect(() => {
    void live.count
    void backend.invoke<Prefs>('craft_prefs').then((p) => (prefs = p))
    if (tab === 'ranking') void backend.invoke<Sheet[]>('craft_ranking').then((r) => (ranking = r))
    if (tab === 'review') void backend.invoke<Review[]>('craft_review').then((r) => (review = r))
    if (tab === 'shopping') void backend.invoke<Shopping>('craft_shopping').then((s) => (shopping = s))
  })
  $effect(() => {
    const [text, craftable] = [query, !resources]
    if (!text.trim()) { found = null; return }
    void backend.invoke<Item[]>('craft_search', { text, craftable }).then((r) => { if (text === query) found = r })
  })

  function open(id: number) { selected = id; query = ''; tab = 'sheet' }
  onTarget((id) => open(Number(id)))
  // La fiche suit l'objet survolé en jeu, sauf si le joueur est en train d'écrire ici.
  onSeen((id) => { if (tab === 'sheet' && !query && !document.activeElement?.matches('input, select')) selected = id })
  function set(command: string, id: number, text: string) {
    const quantity = parseCount(text)
    if (quantity === null) return false
    void backend.invoke(command, { id, quantity }).then(live.bump)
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
  let percent = $state(false)
  let sorted = $derived(percent ? [...ranking].sort((a, b) => (b.margin ?? -Infinity) - (a.margin ?? -Infinity)) : ranking)
  let editing = $state<number | null>(null)
  /** Reste affiché même quand son prix, une fois saisi, le fait sortir de la liste. */
  let edited = $state.raw<Item | null>(null)
</script>

{#snippet quantity(command: string, label: string, id: number, value: number)}
  <Field {label} value={value ? String(value) : ''} commit={(text) => set(command, id, text)} />
{/snippet}

<Frame title="Prix & craft" state={app} pinned={app.settings.panels.craft.pinned}>
  <div role="tablist" class="tabs">
    {#each Object.entries(tabs) as [id, name] (id)}
      <button role="tab" aria-selected={tab === id} onclick={() => (tab = id as keyof typeof tabs)}>{name}</button>
    {/each}
  </div>

  {#if tab === 'sheet'}
    <input type="search" placeholder="Chercher un objet" aria-label="Chercher un objet" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found?.[0] && open(found[0].id)} />
    {#if found}
      <label class="row"><span class="grow mut">Ressources aussi</span><input type="checkbox" bind:checked={resources} /></label>
      <div class="list">
        {#each found as item (item.id)}
          <button class="row go" onclick={() => open(item.id)}><ItemPic icon={item.icon} /><span class="grow">{item.name}</span><span class="mut">{item.kind}, niv. {item.level}</span></button>
        {:else}<p class="mut">Aucun objet trouvé</p>{/each}
      </div>
    {:else if selected !== null}
      {#key selected}<SheetView id={selected} oldAfter={prefs?.oldAfter ?? 24} />{/key}
    {:else}<p class="empty"><b>Survole un objet dans Dofus</b>Son craft et son prix HDV se comparent ici tout seuls. Tu peux aussi le chercher.</p>{/if}
  {:else if tab === 'ranking'}
    <div class="pick" role="radiogroup" aria-label="Objets classés">
      <label><input type="radio" name="scope" checked={!everything} onchange={() => (everything = false)} />Mes objets suivis</label>
      <label><input type="radio" name="scope" checked={everything} onchange={() => (everything = true)} />Tous les crafts</label>
    </div>
    {#if everything}<AllCraftsView state={app} {open} />{:else}
    {#if ranking.length}
      <div class="head"><h3>Bénéfice après taxe</h3>
        <div class="pick unit" role="radiogroup" aria-label="Trier">
          <label><input type="radio" name="sort" aria-label="En kamas" checked={!percent} onchange={() => (percent = false)} />Kamas</label>
          <label><input type="radio" name="sort" aria-label="En %" checked={percent} onchange={() => (percent = true)} />%</label>
        </div></div>
    {/if}
    <ul class="list">
      {#each sorted as s (s.item.id)}
        <li><button class="row go" onclick={() => open(s.item.id)}><ItemPic icon={s.item.icon} size={28} /><span class="grow">{s.item.name}
            {#if s.profit !== null && (s.craft.suspicious || s.priceSuspicious)}<br /><span class="warn">à vérifier</span>
            {:else if s.profit !== null && (s.craft.old || s.priceOld)}<br /><span class="mut">prix anciens</span>{/if}</span>
          {#if s.profit !== null}
            <b class={['num', { gain: s.profit > 0 }]}>{s.craft.estimated || s.priceEstimated ? '≈ ' : ''}{percent && s.margin !== null ? `${signed(Math.round(s.margin / 100))} %` : signed(s.profit)}</b>
          {:else}<span class="mut">{s.decision === 'noPrice' ? 'prix HDV ?' : 'incomplet'}</span>{/if}</button></li>
      {:else}<li class="empty"><b>Aucun objet suivi</b>Suis des objets avec l'étoile de leur fiche : ils seront classés ici.</li>{/each}
    </ul>
    {/if}
  {:else if tab === 'review' && review}
    {#if edited}
      <div class="head"><h2><CopyName name={edited.name} /></h2><button class="btn" onclick={() => (edited = null)}>Terminé</button></div>
      {#key edited.id}<PriceEditor id={edited.id} saved={live.bump} />{/key}
    {/if}
    {#if review.length}<p class="mut">Tes objets suivis et tes courses en dépendent, les plus utiles d'abord.</p>{/if}
    <div class="list">
      {#each review.filter((r) => r.item.id !== edited?.id) as { item, reason, uses, at } (item.id)}
        <div class="row"><ItemPic icon={item.icon} /><span class="grow"><CopyName name={item.name} />{#if uses > 1}<span class="mut">, pour {plural(uses, 'objet')}</span>{/if}</span>
          <button class="price old" aria-label={`Prix de ${item.name}`} title={at ? ago(at) : ''} onclick={() => (edited = item)}>{reasons[reason]}</button></div>
      {:else}{#if !edited}<p class="empty"><b>Rien à revoir</b>Les prix de tes objets suivis et de tes courses sont à jour.</p>{/if}{/each}
    </div>
  {:else if tab === 'shopping' && shopping}
    {#if shopping.basket.length}
      <p class="grand" data-testid="shopping-total">Total{#key shopping.total}<b class="num bump">{shopping.estimated ? '≈ ' : ''}{kamas(shopping.total)} kamas</b>{/key}</p>
      {#if shopping.missing}<p class="warn">Total incomplet : {shopping.missing} prix inconnu{shopping.missing > 1 ? 's' : ''}</p>{/if}
      <Flags suspicious={shopping.suspicious} estimated={shopping.estimated} old={shopping.old} oldAfter={prefs?.oldAfter ?? 24} />
      <h3>Objectif</h3>
      {#each shopping.basket as { item, quantity: n, buying, buyPrice, saving } (item.id)}
        <div class="buy"><ItemPic icon={item.icon} size={22} /><button class="link" onclick={() => open(item.id)}>{item.name}</button><span></span><span class="own">{@render quantity('craft_set_basket', `Quantité : ${item.name}`, item.id, n)}</span>
        {#if buying}<p class="mut">Acheté, pas fabriqué. <button class="small-link" onclick={() => clear({ force: { item: item.id, way: null } })}>Le fabriquer</button></p>
        {:else if buyPrice !== null}<p class={saving ? 'warn' : 'mut'}>À l'achat : {kamas(buyPrice)}{saving ? `, ${kamas(saving)} d'économie` : ''}. <button class="small-link" onclick={() => clear({ force: { item: item.id, way: 'buy' } })}>L'acheter</button></p>{/if}</div>
      {/each}
    {:else}<p class="empty"><b>Ta liste de courses est vide</b>Ajoute des objets depuis leur fiche, avec « À crafter », ou colle une liste.</p>{/if}
    <PasteList saved={live.bump} />
    {#if shopping.basket.length}
      {#if shopping.buy.length}<h3 class="split"><span>À acheter</span><span>Possédé</span></h3>
      {:else}<p class="empty"><b>Tu as tout</b>Il ne reste qu'à fabriquer.</p>{/if}
      <div class="list">
        {#each shopping.buy as { item, quantity: n, cost } (item.id)}
          <div class="buy"><ItemPic icon={item.icon} size={22} /><span>{kamas(n)} × <CopyName name={item.name} /></span>
            <button class={['price', { none: cost.missing > 0, old: cost.old || cost.suspicious }]} aria-label={`Prix de ${item.name}`} aria-expanded={editing === item.id}
              onclick={() => (editing = editing === item.id ? null : item.id)}>{cost.missing ? 'prix ?' : `${cost.estimated ? '≈ ' : ''}${kamas(cost.total)}`}</button>
            <span class="own">{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, shopping.stock[item.id] ?? 0)}</span>
            <div class="hint"><CostHint {cost} /></div>
            {#if editing === item.id}<div class="editor"><PriceEditor id={item.id} saved={live.bump} /></div>{/if}</div>
        {/each}
      </div>
      {#if undoable}<p class="mut" role="status">Ajouté à ce que tu possèdes. <button class="small-link" onclick={undo}>Annuler</button></p>
      {:else if shopping.buy.length}<button class="btn all" title="Ajoute ces quantités à ce que tu possèdes" onclick={haveAll}><Icon name="check" />J'ai tout acheté</button>{/if}
      <h3>À fabriquer</h3>
      {#each shopping.craft as { item, quantity: n, feasible } (item.id)}<div class="buy"><ItemPic icon={item.icon} size={22} /><span>{kamas(n)} × <CopyName name={item.name} />
        {#if !feasible}<br /><span class="warn">tes métiers ne le permettent pas</span>{/if}</span><span></span>
        {#if !shopping.basket.some((l) => l.item.id === item.id)}<span class="own">{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, shopping.stock[item.id] ?? 0)}</span>{/if}</div>{/each}
    {/if}
    {#if shopping.inStock.length}
      <h3 class="split"><span>Aussi en stock</span><span>Possédé</span></h3>
      {#each shopping.inStock as { item, quantity: n } (item.id)}
        <div class="buy"><ItemPic icon={item.icon} size={22} /><span><CopyName name={item.name} /></span><span></span><span class="own">{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, n)}</span></div>
      {/each}
    {/if}
    {#if shopping.moreStock > 0}<p class="mut">Et {plural(shopping.moreStock, 'autre objet')} en stock</p>{/if}
    <div class="even">
      {#if shopping.basket.length}<button class="btn" onclick={() => clear('clearBasket')}>Vider la liste</button>{/if}
      {#if Object.keys(shopping.stock).length}<button class="btn" onclick={() => clear('clearStock')}>Vider le stock</button>{/if}
    </div>
  {:else if tab === 'prefs' && prefs}
    <PrefsView {prefs} saved={live.bump} />
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  p { margin: 4px 0; }
  li b { font-size: 16px; font-weight: 600; }
  li .row { min-height: 40px; line-height: 1.3; }
  li .warn { padding: 0; }
  .gain { color: var(--ac); }
  .unit { width: 116px; margin: 4px 0; }
  .all { display: flex; align-items: center; justify-content: center; gap: 8px; width: 100%; margin: 8px 0; }
  .split { display: flex; justify-content: space-between; }
  .buy { display: grid; grid-template-columns: 22px 1fr auto 46px; align-items: center; gap: 0 7px; min-height: 36px; padding: 2px 0; border-bottom: 1px solid var(--line); line-height: 1.3; }
  .buy > :nth-child(2) { overflow-wrap: anywhere; }
  .buy > p, .hint { grid-column: 2 / -1; margin: 0; }
  .editor { grid-column: 1 / -1; }
  .hint :global(br) { display: none; }
  .own :global(input) { width: 100%; height: 28px; }
</style>
