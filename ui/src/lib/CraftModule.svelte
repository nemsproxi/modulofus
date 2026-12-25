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
      {#each found as item (item.id)}
        <button class="row result link" onclick={() => open(item.id)}><span class="grow">{item.name}</span><span class="mut">{item.kind}, niv. {item.level}</span></button>
      {:else}<p class="mut">Aucun objet trouvé</p>{/each}
    {:else if selected !== null}
      {#key selected}<SheetView id={selected} oldAfter={prefs?.oldAfter ?? 24} />{/key}
    {:else}<p class="mut">Survole un objet dans Dofus, ou cherche-le ici, pour comparer son craft et son prix HDV.</p>{/if}
  {:else if tab === 'ranking'}
    <div class="row" role="radiogroup" aria-label="Objets classés">
      <label><input type="radio" name="scope" checked={!everything} onchange={() => (everything = false)} /> Mes objets suivis</label>
      <label><input type="radio" name="scope" checked={everything} onchange={() => (everything = true)} /> Tous les crafts</label>
    </div>
    {#if everything}<AllCraftsView {open} />{:else}
    {#if ranking.length}
      <div class="row" role="radiogroup" aria-label="Trier">
        <label><input type="radio" name="sort" checked={!percent} onchange={() => (percent = false)} /> En kamas</label>
        <label><input type="radio" name="sort" checked={percent} onchange={() => (percent = true)} /> En %</label>
      </div>
    {/if}
    <ul>
      {#each sorted as s (s.item.id)}
        <li class="row"><button class="grow link" onclick={() => open(s.item.id)}>{s.item.name}</button>
          {#if s.profit !== null}
            {#if s.craft.suspicious || s.priceSuspicious}<span class="warn">à vérifier</span>
            {:else if s.craft.old || s.priceOld}<span class="mut">prix anciens</span>{/if}
            <span class={['num', { gain: s.profit > 0 }]}>{s.craft.estimated || s.priceEstimated ? '≈ ' : ''}{percent && s.margin !== null ? `${signed(Math.round(s.margin / 100))} %` : signed(s.profit)}</span>
          {:else}<span class="mut">{s.decision === 'noPrice' ? 'prix HDV ?' : 'incomplet'}</span>{/if}</li>
      {:else}<li class="mut">Suis des objets avec l'étoile de leur fiche : ils seront classés ici.</li>{/each}
    </ul>
    {#if ranking.length}<p class="mut">Bénéfice par objet, après taxe</p>{/if}
    {/if}
  {:else if tab === 'review' && review}
    {#if review.length}<p class="mut">Tes objets suivis et tes courses dépendent de ces prix, les plus utiles d'abord.</p>{/if}
    {#if edited}
      <div class="row"><b class="grow"><CopyName name={edited.name} /></b><button class="btn" onclick={() => (edited = null)}>Terminé</button></div>
      {#key edited.id}<PriceEditor id={edited.id} saved={live.bump} />{/key}
    {/if}
    {#each review.filter((r) => r.item.id !== edited?.id) as { item, reason, uses, at } (item.id)}
      <div class="row"><span class="grow"><CopyName name={item.name} /><br /><span class="mut">{plural(uses, 'objet')} en {uses > 1 ? 'dépendent' : 'dépend'}</span></span>
        <button class="price old" aria-label={`Prix de ${item.name}`} title={at ? ago(at) : ''} onclick={() => (edited = item)}>{reasons[reason]}</button></div>
    {:else}{#if !edited}<p class="mut">Rien à revoir : les prix de tes objets suivis et de tes courses sont à jour.</p>{/if}{/each}
  {:else if tab === 'shopping' && shopping}
    <PasteList saved={live.bump} />
    {#if shopping.basket.length}
      <h3>Objectif</h3>
      {#each shopping.basket as { item, quantity: n, buying, buyPrice, saving } (item.id)}
        <div class="row"><button class="grow link" onclick={() => open(item.id)}>{item.name}</button>{@render quantity('craft_set_basket', `Quantité : ${item.name}`, item.id, n)}</div>
        {#if buying}<p class="mut">Acheté, pas fabriqué. <button class="small-link" onclick={() => clear({ force: { item: item.id, way: null } })}>Le fabriquer</button></p>
        {:else if buyPrice !== null}<p class={saving ? 'warn' : 'mut'}>À l'achat : {kamas(buyPrice)}{saving ? `, ${kamas(saving)} d'économie` : ''}. <button class="small-link" onclick={() => clear({ force: { item: item.id, way: 'buy' } })}>L'acheter</button></p>{/if}
      {/each}
      <h3 class="split"><span>À acheter</span><span>Possédé</span></h3>
      {#each shopping.buy as { item, quantity: n, cost } (item.id)}
        <div class="row"><span class="grow">{kamas(n)} × <CopyName name={item.name} /><br />
          <button class={['price', { none: cost.missing > 0, old: cost.old || cost.suspicious }]} aria-label={`Prix de ${item.name}`} aria-expanded={editing === item.id}
            onclick={() => (editing = editing === item.id ? null : item.id)}>{cost.missing ? 'prix ?' : `${cost.estimated ? '≈ ' : ''}${kamas(cost.total)}`}</button>
          <CostHint {cost} /></span>
          {@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, shopping.stock[item.id] ?? 0)}</div>
        {#if editing === item.id}<PriceEditor id={item.id} saved={live.bump} />{/if}
      {/each}
      <h3>À fabriquer</h3>
      {#each shopping.craft as { item, quantity: n, feasible } (item.id)}<div class="row"><span class="grow">{kamas(n)} × <CopyName name={item.name} />
        {#if !feasible}<br /><span class="warn">tes métiers ne le permettent pas</span>{/if}</span>
        {#if !shopping.basket.some((l) => l.item.id === item.id)}{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, shopping.stock[item.id] ?? 0)}{/if}</div>{/each}
      <p class="sum" data-testid="shopping-total"><b>Total</b><b class="num">{shopping.estimated ? '≈ ' : ''}{kamas(shopping.total)} kamas</b></p>
      {#if shopping.missing}<p class="warn">Total incomplet : {shopping.missing} prix inconnu{shopping.missing > 1 ? 's' : ''}</p>{/if}
      <Flags suspicious={shopping.suspicious} estimated={shopping.estimated} old={shopping.old} oldAfter={prefs?.oldAfter ?? 24} />
      <button class="btn" onclick={() => clear('clearBasket')}>Vider la liste</button>
    {:else}<p class="mut">Ajoute des objets depuis leur fiche, avec « À crafter », ou colle une liste.</p>{/if}
    {#if shopping.inStock.length}
      <h3 class="split"><span>Aussi en stock</span><span>Possédé</span></h3>
      {#each shopping.inStock as { item, quantity: n } (item.id)}
        <div class="row"><span class="grow"><CopyName name={item.name} /></span>{@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, n)}</div>
      {/each}
    {/if}
    {#if shopping.moreStock > 0}<p class="mut">Et {plural(shopping.moreStock, 'autre objet')} en stock</p>{/if}
    {#if Object.keys(shopping.stock).length}<button class="btn" onclick={() => clear('clearStock')}>Vider le stock</button>{/if}
  {:else if tab === 'prefs' && prefs}
    <PrefsView {prefs} saved={live.bump} />
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  .result { width: 100%; }
  .gain { color: var(--ac); }
  li .warn { padding: 0; }
  label { display: flex; align-items: center; gap: 6px; margin-right: 12px; }
  .split { display: flex; justify-content: space-between; }
</style>
