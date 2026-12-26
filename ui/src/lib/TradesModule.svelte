<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Item, Prefs, SalesView, Sheet, Trade, TradeChange, TradesView } from '../workshop'
  import AwayList from './AwayList.svelte'
  import CopyName, { copy, toast } from './CopyName.svelte'
  import { ago, kamas, lots, parseCount, parsePrice, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'
  import { bestSale } from './sale'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const periods = [{ days: 7, name: '7 jours' }, { days: 30, name: '30 jours' }, { days: 0, name: 'Tout' }]
  let days = $state(0)
  let view = $state.raw<TradesView | null>(null)
  let query = $state('')
  let found = $state.raw<Item[]>([])
  let picked = $state.raw<Item | null>(null)
  let sheet = $state.raw<Sheet | null>(null)
  let selling = $state(false)
  let quantity = $state('1')
  let price = $state('')
  let error = $state('')
  let repricing = $state<number | null>(null)
  let newPrice = $state('')
  let fee = $state('')
  let pasting = $state(false)
  let text = $state('')
  let read = $state.raw<SalesView | null>(null)
  /** Ventes à ajouter. Celles déjà notées sont décochées d'avance. */
  let checked = $state<boolean[]>([])
  let chosen = $derived(read?.sales.found.filter((_, i) => checked[i]) ?? [])
  let oldAfter = $state(24)
  let tax = $state(200)

  $effect(() => {
    void live.count
    const wanted = days
    void backend.invoke<TradesView>('trades_get', { days: wanted || null }).then((v) => { if (wanted === days) view = v })
  })
  $effect(() => {
    const wanted = query
    if (!wanted.trim()) { found = []; return }
    void backend.invoke<Item[]>('craft_search', { text: wanted, craftable: false }).then((r) => { if (wanted === query) found = r ?? [] })
  })
  function pick(item: Item) {
    picked = item
    query = ''
    sheet = null
    // Ne pas garder le prix d'un autre objet.
    quantity = '1'
    price = ''
  }
  $effect(() => {
    void live.count
    void backend.invoke<Prefs>('craft_prefs').then((p) => { oldAfter = p?.oldAfter ?? 24; tax = p?.tax ?? 200 })
  })
  // Relue à chaque changement : le prix vient peut-être d'être corrigé dans une autre fenêtre.
  $effect(() => {
    void live.count
    const item = picked
    if (!item) return
    void backend.invoke<Sheet>('craft_sheet', { id: item.id }).then((s) => { if (picked === item) sheet = s })
  })
  async function readChat() {
    const r = await backend.invoke<SalesView>('trades_read', { text })
    checked = r.sales.known.map((k) => !k)
    read = r
  }
  async function change(change: TradeChange) {
    error = ''
    try { await backend.invoke('trades_change', { change }); live.bump(); return true } catch (e) { error = String(e); return false }
  }
  async function add(e: SubmitEvent) {
    e.preventDefault()
    const [n, total] = [parseCount(quantity, 1, 1_000_000), parsePrice(price)]
    if (!n) { error = 'Quantité impossible.'; return }
    if (!total) { error = 'Prix illisible. Exemples : 1200, 12k, 1,5m'; return }
    const sale = { item: picked!.id, quantity: n, price: total }
    if (await change(selling ? { list: sale } : { buy: sale })) { picked = null; quantity = '1'; price = '' }
  }
  function startReprice(t: Trade) { repricing = repricing === t.id ? null : t.id; newPrice = ''; fee = '' }
  async function reprice(e: SubmitEvent) {
    e.preventDefault()
    const [to, paid] = [parsePrice(newPrice), parsePrice(fee)]
    if (!to || paid === undefined) { error = 'Prix illisible. Exemples : 1200, 12k, 1,5m'; return }
    if (await change({ reprice: { id: repricing!, price: to, fee: paid ?? Math.ceil((to * tax) / 10_000) } })) repricing = null
  }
  const closePaste = () => { pasting = false; text = ''; read = null }
  async function addSales() { if (await change({ sales: chosen })) closePaste() }

  const name = (id: number) => view?.names[id] ?? `Objet ${id}`
  let listed = $derived(view?.trades.filter((t) => t.state === 'listed').sort((a, b) => b.at - a.at) ?? [])
  let past = $derived((view?.trades.filter((t) => t.state !== 'listed') ?? []).sort((a, b) => (b.closedAt ?? b.at) - (a.closedAt ?? a.at)))
  /** Listes montrées en entier. */
  let whole = $state({ listed: false, items: false, past: false })
  const cut = <T,>(list: T[], name: keyof typeof whole, most: number) => (whole[name] ? list : list.slice(0, 5)).slice(0, most)
  const states = { bought: 'acheté', sold: 'vendu', withdrawn: 'retiré', listed: 'en vente' }
  let best = $derived(sheet && !sheet.item.equipment ? bestSale(parseCount(quantity, 1, 1_000_000) ?? 0, sheet.offers) : null)
  let offer = $derived(sheet?.offers.find((o) => o.lot === (parseCount(quantity) ?? 0)) ?? null)
  let doubtful = $derived(offer !== null && (sheet!.toVerify.includes(offer.lot) || Date.now() / 1000 - offer.at > oldAfter * 3600))
  let oldest = $derived(best?.lots.length ? Math.min(...sheet!.offers.filter((o) => best.lots.some(([l]) => l === o.lot)).map((o) => o.at)) : 0)
</script>

<Frame title="Achats & ventes" state={app} pinned={app.settings.panels.trades.pinned}
  help="Tes ventes s'ajoutent seules avec l'écoute réseau. Ce qui est encore en vente n'est pas compté dans le bilan. ≈ : un lot n'est plus à l'HDV, vendu ou repris par toi.">
  {#if !picked}<AwayList />{/if}
  {#if picked}
    <form onsubmit={add}>
      <div class="head"><ItemPic icon={picked.icon} size={32} /><h2><CopyName name={picked.name} /></h2><button type="button" class="small-link" onclick={() => (picked = null)}>Changer</button></div>
      <div class="pick" role="radiogroup" aria-label="Achat ou vente">
        <label><input type="radio" name="kind" checked={!selling} onchange={() => (selling = false)} />Je l'achète</label>
        <label><input type="radio" name="kind" checked={selling} onchange={() => (selling = true)} />Je le mets en vente</label>
      </div>
      <div class="fields">
        <label>Quantité<input aria-label="Quantité" inputmode="numeric" autocomplete="off" bind:value={quantity} /></label>
        <label>Prix total<input aria-label="Prix total" inputmode="decimal" autocomplete="off" bind:value={price} /></label>
      </div>
      {#if selling && offer && offer.price > 1}<button type="button" class="btn wide" onclick={() => { price = String(offer.price - 1); void copy(price) }}><Icon name="copy" /><span class="grow">Copier 1 kama de moins</span><b class="num">{kamas(offer.price - 1)}</b></button>
        <p class={doubtful ? 'warn' : 'mut'}>Vu {ago(offer.at)}{doubtful ? ', à revérifier avant de vendre' : ''}</p>{/if}
      {#if selling && best?.lots.length}
        <p class="mut" title={`Meilleure découpe, avant taxe${best.left ? `, ${kamas(best.left)} sans lot` : ''}. Prix vus ${ago(oldest)}`}>{lots(best.lots)} : {kamas(best.total)}</p>
      {/if}
      <button class="btn main">Noter</button>
    </form>
  {:else}
    <input type="search" aria-label="Objet acheté ou vendu" placeholder="Noter un achat ou une vente" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found[0] && pick(found[0])} />
    {#if query.trim()}
      <div class="list">{#each found as item (item.id)}<button class="row go" onclick={() => pick(item)}><ItemPic icon={item.icon} /><span class="grow">{item.name}</span><span class="mut">niv. {item.level}</span></button>
        {:else}<p class="empty"><b>Aucun objet trouvé</b></p>{/each}</div>
    {/if}
  {/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  {#if view && !picked}
    <div class="head"><h3>En vente</h3>{#if !pasting}<button class="small-link" onclick={() => (pasting = true)}>Coller le chat</button>{/if}</div>
    {#if pasting}
      <div class="paste">
        <textarea aria-label="Texte du chat" placeholder={'Colle ici les lignes du chat :\nBanque : + 12 000 Kamas (vente : 100 Sable Fin).'} bind:value={text} oninput={() => (read = null)}></textarea>
        {#if read}
          {#each read.sales.found as s, i (i)}<label class="row"><input type="checkbox" bind:checked={checked[i]} /><span class="grow">{kamas(s.quantity)} × {read.names[s.item]}{#if read.sales.known[i]}<br /><span class="mut">déjà notée</span>{/if}</span><span class="num">{kamas(s.price)}</span></label>
          {:else}<p class="mut">Aucune vente reconnue</p>{/each}
          {#each read.sales.unknown as line, i (i)}<p class="warn">Objet pas reconnu : {line}</p>{/each}
        {/if}
        <div class="buttons">
          {#if read?.sales.found.length}<button class="btn" disabled={!chosen.length} onclick={addSales}>Ajouter {plural(chosen.length, 'vente')}</button>
          {:else}<button class="btn" disabled={!text.trim()} onclick={readChat}>Lire</button>{/if}
          <button class="btn" onclick={closePaste}>Annuler</button>
        </div>
      </div>
    {/if}
    <div class="list">
      {#each cut(listed, 'listed', Infinity) as t (t.id)}
        <div class="sale">
          <ItemPic id={t.item} size={32} />
          <span class="what">{kamas(t.quantity)} × <CopyName name={name(t.item)} /></span>{#key t.price}<b class="num bump">{kamas(t.price)}</b>{/key}
          <span class="mut" title={t.changes ? `${plural(t.changes, 'changement')} de prix` : undefined}>{ago(t.at)}</span>
          <span class="acts">
            <button aria-label={`Vendu : ${name(t.item)}`} title="Vendu" onclick={() => change({ sold: t.id })}><Icon name="check" /></button>
            <button aria-label={`Changer le prix : ${name(t.item)}`} title="Changer le prix" aria-expanded={repricing === t.id} onclick={() => startReprice(t)}><Icon name="edit" /></button>
            <button aria-label={`Retiré : ${name(t.item)}`} title="Retiré de l'HDV" onclick={() => change({ withdraw: t.id })}><Icon name="out" /></button>
          </span>
          {#if repricing === t.id}
            <form class="reprice" onsubmit={reprice}>
              <div class="fields">
                <label>Nouveau prix<input aria-label="Nouveau prix" inputmode="decimal" autocomplete="off" bind:value={newPrice} /></label>
                <label>Frais payés<input aria-label="Frais payés" inputmode="decimal" autocomplete="off" placeholder={`${String(tax / 100).replace('.', ',')} % du prix`} bind:value={fee} /></label>
              </div>
              <button class="btn">Enregistrer</button>
            </form>
          {/if}
        </div>
      {:else}<p class="empty"><b>Rien en vente</b></p>{/each}
    </div>
    {#if !listed.length}<ListenHelp state={app} />{/if}
    {#if listed.length > 5}<button class="more" onclick={() => (whole.listed = !whole.listed)}>{whole.listed ? 'Voir moins' : `Voir les ${listed.length}`}</button>{/if}

    <div class="pick period" role="radiogroup" aria-label="Durée">
      {#each periods as p (p.days)}<label><input type="radio" name="period" checked={days === p.days} onchange={() => (days = p.days)} />{p.name}</label>{/each}
    </div>
    <div class="line"><span class="grow">Ventes</span><span class="num">{kamas(view.summary.sold)}</span></div>
    <div class="line"><span class="grow">Achats</span><span class="num">{signed(-view.summary.bought)}</span></div>
    <div class="line"><span class="grow">Taxes</span><span class="num">{signed(-view.summary.fees)}</span></div>
    <p class="grand" data-testid="balance">Bilan{#key view.summary.balance}<b class="num bump">{signed(view.summary.balance)} kamas</b>{/key}</p>
    {#if view.summary.pending}<div class="line mut"><span class="grow">En attente</span><span class="num">{kamas(view.summary.pending)}</span></div>{/if}
    {#if view.summary.items.length}
      <details><summary>Par objet</summary>
      {#each cut(view.summary.items, 'items', 20) as i (i.item)}<div class="line"><ItemPic id={i.item} size={22} /><span class="grow">{name(i.item)}</span><span class={['num', { gain: i.balance > 0 }]}>{signed(i.balance)}</span></div>{/each}
      {#if view.summary.items.length > 5 && !whole.items}<button class="more" onclick={() => (whole.items = true)}>Voir plus</button>{/if}
      </details>
    {/if}
    {#if past.length}
      <details><summary>Historique <span class="mut">{past.length}</span></summary>
      <div class="list">
        {#each cut(past, 'past', 15) as t (t.id)}
          <div class="past"><ItemPic id={t.item} size={28} /><span class="grow">{kamas(t.quantity)} × {name(t.item)}<br /><span class="mut">{states[t.state]} {ago(t.closedAt ?? t.at)}</span>
              {#if t.guessed}<br /><span class="mut" title="Le lot n'était plus à l'HDV : la vente est déduite">déduit <button class="small-link" aria-label={`Je l'avais repris : ${name(t.item)}`} onclick={() => change({ notSold: t.id })}>Je l'avais repris</button></span>{/if}</span><span class="num">{kamas(t.price)}</span>
            <button class="x" aria-label={`Effacer : ${name(t.item)}`} title="Effacer cette ligne" onclick={() => change({ remove: t.id })}><Icon name="close" /></button></div>
        {/each}
      </div>
      {#if past.length > 5 && !whole.past}<button class="more" onclick={() => (whole.past = true)}>Voir plus</button>{/if}
      </details>
    {/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  form { padding-bottom: 8px; }
  form .head { align-items: center; }
  .wide { display: flex; align-items: center; gap: 8px; width: 100%; }
  .btn.main { margin-top: 8px; }
  .paste { padding-bottom: 4px; }
  .sale { display: grid; grid-template-columns: 32px 1fr auto; align-items: center; gap: 1px 8px; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .sale > b { font-size: 16px; font-weight: 600; justify-self: end; }
  .sale > :global(.pic) { grid-row: 1 / span 2; }
  .what { overflow-wrap: anywhere; }
  .reprice { grid-column: 1 / -1; padding: 0; animation: arrive .16s ease-out; }
  .period { margin: 14px 0 4px; }
  .line, .past { display: flex; align-items: center; gap: 8px; min-height: 28px; }
  .past { min-height: 44px; line-height: 1.3; }
  .gain { color: var(--ac); }
</style>
