<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Item, Prefs, SalesView, Sheet, Trade, TradeChange, TradesView } from '../workshop'
  import CopyName, { copy, toast } from './CopyName.svelte'
  import { ago, kamas, lots, parseCount, parsePrice, plural, signed } from './format'
  import Frame from './Frame.svelte'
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
  let listed = $derived(view?.trades.filter((t) => t.state === 'listed') ?? [])
  let past = $derived((view?.trades.filter((t) => t.state !== 'listed') ?? []).sort((a, b) => (b.closedAt ?? b.at) - (a.closedAt ?? a.at)))
  const states = { bought: 'acheté', sold: 'vendu', withdrawn: 'retiré', listed: 'en vente' }
  let best = $derived(sheet && !sheet.item.equipment ? bestSale(parseCount(quantity, 1, 1_000_000) ?? 0, sheet.offers) : null)
  let offer = $derived(sheet?.offers.find((o) => o.lot === (parseCount(quantity) ?? 0)) ?? null)
  let doubtful = $derived(offer !== null && (sheet!.toVerify.includes(offer.lot) || Date.now() / 1000 - offer.at > oldAfter * 3600))
  let oldest = $derived(best?.lots.length ? Math.min(...sheet!.offers.filter((o) => best.lots.some(([l]) => l === o.lot)).map((o) => o.at)) : 0)
</script>

<Frame title="Achats & ventes" state={app} pinned={app.settings.panels.trades.pinned}>
  {#if picked}
    <form onsubmit={add}>
      <div class="row"><b class="grow"><CopyName name={picked.name} /></b><button type="button" class="small-link" onclick={() => (picked = null)}>Changer</button></div>
      <div class="row choice">
        <label><input type="radio" name="kind" checked={!selling} onchange={() => (selling = false)} /> Je l'achète</label>
        <label><input type="radio" name="kind" checked={selling} onchange={() => (selling = true)} /> Je le mets en vente</label>
      </div>
      <div class="row"><span class="grow">Quantité</span><input class="small" aria-label="Quantité" inputmode="numeric" autocomplete="off" bind:value={quantity} /></div>
      <div class="row"><span class="grow">Prix total</span><input class="wide" aria-label="Prix total" inputmode="decimal" autocomplete="off" bind:value={price} /></div>
      {#if selling && offer && offer.price > 1}<button type="button" class="small-link" onclick={() => { price = String(offer.price - 1); void copy(price) }}>Copier 1 kama de moins que l'HDV : {kamas(offer.price - 1)}</button>
        <p class={doubtful ? 'warn' : 'mut'}>Prix relevé {ago(offer.at)}{doubtful ? ', à revérifier avant de vendre' : ''}</p>{/if}
      {#if selling && best?.lots.length}
        <p class="mut">Meilleure découpe : {lots(best.lots)}, soit {kamas(best.total)} kamas avant taxe{best.left ? `, ${kamas(best.left)} sans lot` : ''}. Prix relevés {ago(oldest)}</p>
      {/if}
      <div class="buttons"><button class="btn">Noter</button></div>
    </form>
  {:else}
    <input type="search" aria-label="Objet acheté ou vendu" placeholder="Objet acheté ou vendu" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found[0] && pick(found[0])} />
    {#if query.trim()}
      {#each found as item (item.id)}<button class="row result link" onclick={() => pick(item)}><span class="grow">{item.name}</span><span class="mut">niv. {item.level}</span></button>
      {:else}<p class="mut">Aucun objet trouvé</p>{/each}
    {/if}
  {/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  {#if view}
    <h3>En vente</h3>
    {#each listed as t (t.id)}
      <div class="item"><span>{kamas(t.quantity)} × <CopyName name={name(t.item)} /></span><b class="num">{kamas(t.price)}</b>
        <span class="mut">{ago(t.at)}{t.changes ? `, ${plural(t.changes, 'changement')} de prix` : ''}</span></div>
      <div class="buttons">
        <button class="btn" aria-label={`Vendu : ${name(t.item)}`} onclick={() => change({ sold: t.id })}>Vendu</button>
        <button class="btn" aria-label={`Changer le prix : ${name(t.item)}`} aria-expanded={repricing === t.id} onclick={() => startReprice(t)}>Changer le prix</button>
        <button class="btn" aria-label={`Retiré : ${name(t.item)}`} onclick={() => change({ withdraw: t.id })}>Retiré</button>
      </div>
      {#if repricing === t.id}
        <form onsubmit={reprice}>
          <div class="row"><span class="grow">Nouveau prix</span><input class="wide" aria-label="Nouveau prix" inputmode="decimal" autocomplete="off" bind:value={newPrice} /></div>
          <div class="row"><span class="grow">Frais payés<br /><span class="mut">Vide : {String(tax / 100).replace('.', ',')} % du nouveau prix</span></span><input class="wide" aria-label="Frais payés" inputmode="decimal" autocomplete="off" bind:value={fee} /></div>
          <div class="buttons"><button class="btn">Enregistrer</button></div>
        </form>
      {/if}
    {:else}<p class="mut">Rien en vente.</p>{/each}

    {#if pasting}
      <textarea aria-label="Texte du chat" placeholder={'Colle ici les lignes du chat :\nBanque : + 12 000 Kamas (vente : 100 Sable Fin).'} bind:value={text} oninput={() => (read = null)}></textarea>
      {#if read}
        {#each read.sales.found as s, i (i)}<label class="row"><input type="checkbox" bind:checked={checked[i]} /><span class="grow">{kamas(s.quantity)} × {read.names[s.item]}{#if read.sales.known[i]}<br /><span class="mut">déjà notée</span>{/if}</span><span class="num">{kamas(s.price)}</span></label>
        {:else}<p class="mut">Aucune vente reconnue dans ce texte.</p>{/each}
        {#each read.sales.unknown as line, i (i)}<p class="warn">Objet pas reconnu : {line}</p>{/each}
      {/if}
      <div class="buttons">
        {#if read?.sales.found.length}<button class="btn" disabled={!chosen.length} onclick={addSales}>Ajouter {plural(chosen.length, 'vente')}</button>
        {:else}<button class="btn" disabled={!text.trim()} onclick={readChat}>Lire</button>{/if}
        <button class="btn" onclick={closePaste}>Annuler</button>
      </div>
    {:else}<div class="buttons"><button class="btn" onclick={() => (pasting = true)}>Coller le chat</button></div>{/if}

    <h3>Bilan</h3>
    <div class="row choice" role="radiogroup" aria-label="Durée">
      {#each periods as p (p.days)}<label><input type="radio" name="period" checked={days === p.days} onchange={() => (days = p.days)} /> {p.name}</label>{/each}
    </div>
    <div class="row"><span class="grow">Ventes</span><span class="num">{kamas(view.summary.sold)}</span></div>
    <div class="row"><span class="grow">Achats</span><span class="num">{signed(-view.summary.bought)}</span></div>
    <div class="row"><span class="grow">Taxes et frais</span><span class="num">{signed(-view.summary.fees)}</span></div>
    <p class="sum" data-testid="balance"><b>Bilan</b><b class="num">{signed(view.summary.balance)} kamas</b></p>
    {#if view.summary.pending}<p class="mut">En vente : {kamas(view.summary.pending)} kamas, pas encore comptés</p>{/if}
    {#if view.summary.items.length}
      <h3>Par objet</h3>
      {#each view.summary.items.slice(0, 20) as i (i.item)}<div class="row"><span class="grow">{name(i.item)}</span><span class={['num', { gain: i.balance > 0 }]}>{signed(i.balance)}</span></div>{/each}
    {/if}
    {#if past.length}
      <h3>Dernières lignes</h3>
      {#each past.slice(0, 15) as t (t.id)}
        <div class="row"><span class="grow">{kamas(t.quantity)} × {name(t.item)}<br /><span class="mut">{states[t.state]} {ago(t.closedAt ?? t.at)}</span>
            {#if t.guessed}<br /><span class="mut">Il n'était plus à l'HDV. <button class="small-link" aria-label={`Je l'avais repris : ${name(t.item)}`} onclick={() => change({ notSold: t.id })}>Je l'avais repris</button></span>{/if}</span><span class="num">{kamas(t.price)}</span>
          <button class="mut link" aria-label={`Effacer : ${name(t.item)}`} title="Effacer cette ligne" onclick={() => change({ remove: t.id })}>✕</button></div>
      {/each}
    {/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .result { width: 100%; }
  .choice { flex-wrap: wrap; gap: 4px 14px; }
  .choice label { display: flex; align-items: center; gap: 6px; }
  .wide { width: 104px; text-align: right; }
  .item { display: grid; grid-template-columns: 1fr auto; gap: 0 8px; padding-top: 6px; }
  .item .mut { grid-column: 1 / -1; }
  .gain { color: var(--ac); }
  form { padding-bottom: 6px; }
  p { margin: 4px 0; }
</style>
