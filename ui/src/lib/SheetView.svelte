<script lang="ts">
  import { backend } from '../api'
  import type { Demand, Fair, Force, Sheet } from '../workshop'
  import CopyName, { copy } from './CopyName.svelte'
  import { itemPage, openSite } from './links'
  import CostHint from './CostHint.svelte'
  import { pace, sells, sellsOrNot } from './demand'
  import Field from './Field.svelte'
  import Flags from './Flags.svelte'
  import Icon from './Icon.svelte'
  import { ago, kamas, parseCount, parsePrice, signed } from './format'
  import ItemPic from './ItemPic.svelte'
  import { jets } from './jets'
  import { changes } from './live.svelte'
  import { gains } from './marks'
  import PriceEditor from './PriceEditor.svelte'

  let { id, oldAfter }: { id: number; oldAfter: number } = $props()
  const live = changes()
  let s = $state.raw<Sheet | null>(null)
  let demand = $state.raw<Demand | null | undefined>()
  let fair = $state.raw<Fair[] | null>(null)
  let editing = $state<number | null>(null)
  /** Bénéfice en le brisant, si son coefficient est récent. */
  let crush = $state<number | null>(null)

  $effect(() => {
    void live.count
    const wanted = id
    // Ensemble : la fiche ne grandit pas d'une ligne juste après son arrivée.
    const broken = backend.invoke<{ id: number; crush: number | null }[]>('search_details', { items: [wanted] }).catch(() => null)
    void Promise.all([backend.invoke<Sheet | null>('craft_sheet', { id: wanted }), broken]).then(([r, l]) => { if (wanted === id) [s, crush] = [r, l?.find((d) => d.id === wanted)?.crush ?? null] })
    void backend.invoke<Demand | null>('craft_demand', { id: wanted }).then((d) => { if (wanted === id) demand = d ?? null })
    void backend.invoke<Fair[]>('gear_worth', { id: wanted }).then((f) => { if (wanted === id) fair = f ?? null })
  })
  const edit = (item: number) => (editing = editing === item ? null : item)

  function count(text: string, min: number, apply: (n: number) => Promise<unknown>) {
    const n = parseCount(text, min)
    if (n === null) return false
    void apply(n).then(live.bump)
  }
  const force = (item: number, way: Force | null) => void backend.invoke('craft_change', { change: { force: { item, way } } }).then(live.bump)
  function alert(text: string) {
    const price = parsePrice(text)
    if (price === undefined) return false
    void backend.invoke('craft_change', { change: { alert: { item: id, price } } }).then(live.bump)
  }
  async function follow() {
    await backend.invoke('craft_follow', { id, on: !s!.followed })
    live.bump()
  }
</script>

{#snippet rate()}{#if sells(demand)}<span class={['sells', demand!.verdict === 'slow' ? 'warn' : 'mut']} title={sells(demand)}>{pace(demand)}</span>{/if}{/snippet}
{#if s}
  <div class="head">
    <ItemPic icon={s.item.icon} size={36} />
    <h2 aria-label={s.item.name}><CopyName name={s.item.name} /></h2>
    <button class="star" aria-label="Suivre" aria-pressed={s.followed} title="Suivre : dans le classement, et signalé dans À acheter quand il est à bon prix" onclick={follow}>
      <svg viewBox="0 0 24 24"><path d="M12 3l2.8 5.9 6.2.8-4.6 4.4 1.2 6.4-5.6-3.1-5.6 3.1 1.2-6.4L3 9.7l6.2-.8z" /></svg>
    </button>
  </div>
  <p class="mut sub">{s.item.kind} niv. {s.item.level}</p>
  {#if s.followed}
    <div class="row" title={`À l'unité. Sans choix de ta part : ${s.alertAuto === null ? 'prix habituel pas encore connu' : 'un quart sous son prix habituel'}`}><span class="grow">Me prévenir sous</span>
      <span class="limit"><Field label="Me prévenir sous, à l'unité" small={false} mode="decimal" placeholder={s.alertAuto === null ? 'ton prix' : kamas(s.alertAuto)} value={s.alert === null ? '' : kamas(s.alert)} commit={alert} /></span></div>
  {/if}
  {#if !s.feasible}<p class="warn">Métier trop bas</p>{/if}

  <div class={['duel', { alone: !s.craftable }]}>
    {#if s.craftable}<div class={{ won: s.decision === 'craft' }} data-testid="total"><span>Craft</span>
        <b class="num">{s.craft.missing ? 'incomplet' : `${s.craft.estimated ? '≈ ' : ''}${kamas(s.craft.total)}`}</b></div>{/if}
    <div class={{ won: s.decision === 'buy' }}><span>HDV{#if s.price?.shared}, vu par un autre{/if}</span>
      <b><button class={['price', { none: !s.price, old: s.priceOld || s.priceSuspicious }]} aria-label={`Prix de ${s.item.name}`} aria-expanded={editing === s.item.id}
        onclick={() => edit(s!.item.id)}>{s.price ? `${s.priceEstimated ? '≈ ' : ''}${kamas(s.price.price)}` : 'prix ?'}</button></b></div>
  </div>
  {#if jets(fair)}<div class="row" title="D'après les annonces aux jets au moins aussi bons que les tiens"><span class="grow">Jets égaux</span><span class="mut right">{jets(fair)}</span></div>{/if}
  {#if editing === s.item.id}<PriceEditor id={s.item.id} saved={live.bump} />{/if}
  {#if s.craftable}
    <div class="decision" data-testid="decision">
      {#if s.decision === 'incomplete'}<b>Il manque {kamas(s.craft.missing)} prix</b>
      {:else if s.decision === 'noPrice'}<b>Il manque le prix HDV</b>
      {:else if s.saving === 0}<b>Même prix</b>
      {:else}<b>{s.decision === 'craft' ? 'Crafter' : 'Acheter'}, {kamas(Math.abs(s.saving!))} d'économie</b>{/if}
      {#each gains(s.profit, crush) as g, i (g.way)}<span class={['gain num', { best: !i && g.gain > 0 }]} title={`Fabrique et ${g.name.toLowerCase()}, après taxe`}><Icon name={g.icon} />{g.name}<b>{signed(g.gain)}</b>{#if g.way === 'sell' && s.margin !== null}({signed(Math.round(s.margin / 100))} %){/if}{#if g.way === 'sell'}{@render rate()}{/if}</span>{/each}
      {#if s.profit === null}{@render rate()}{/if}
    </div>
    <Flags suspicious={s.craft.suspicious || s.priceSuspicious} estimated={s.craft.estimated || s.priceEstimated} old={s.craft.old || s.priceOld} {oldAfter} />
  {:else if sells(demand)}<p class={demand!.verdict === 'slow' ? 'warn' : 'mut'} title={sells(demand)}>{pace(demand)}</p>{/if}

  {#each s.ingredients as { item, quantity, cost, forced } (item.id)}
    <div class="row">
      <ItemPic icon={item.icon} />
      <span class="grow">{kamas(quantity)} × <CopyName name={item.name} /></span>
      {#if cost.craft}<span class="tag">à crafter</span>{/if}
      <button class={['price', { none: cost.missing > 0, old: cost.old || cost.suspicious }]} aria-label={`Prix de ${item.name}`} aria-expanded={editing === item.id}
        title={cost.missing ? 'Ajouter un prix' : [cost.suspicious && 'à vérifier', cost.oldest && ago(cost.oldest)].filter(Boolean).join(', ')}
        onclick={() => edit(item.id)}>{cost.missing ? 'prix ?' : `${cost.estimated ? '≈ ' : ''}${kamas(cost.total)}`}</button>
    </div>
    {#if editing === item.id}
      {#if item.craftable}<div class="row"><span class="grow">Acheter ou fabriquer</span><select aria-label={item.name} value={forced ?? ''} onchange={(e) => force(item.id, (e.currentTarget.value || null) as Force | null)}>
          <option value="">Auto</option><option value="buy">Acheter</option><option value="craft">Fabriquer</option></select></div>{/if}
      <CostHint {cost} />
      <PriceEditor id={item.id} saved={live.bump} />
    {/if}
  {/each}

  {#if s.craftable}
    <div class="row"><span class="grow">Aux courses</span>
      <Field label="Aux courses" value={s.inBasket ? String(s.inBasket) : ''} commit={(t) => count(t, 0, (quantity) => backend.invoke('craft_set_basket', { id, quantity }))} /></div>
  {/if}
  {let lowest = $derived(s.offers.find((o) => o.lot === 1)?.price ?? 0)}
  {#if lowest > 1}<button class="btn wide" onclick={() => copy(String(lowest - 1))}><Icon name="copy" />Copier 1 kama de moins<b class="num" aria-hidden="true">{kamas(lowest - 1)}</b></button>{/if}
  <details><summary>Plus</summary>
    {#if s.craftable}<div class="row"><span class="grow">Obtenus par craft</span>
        <Field label="Objets obtenus par craft" value={String(s.makes)} commit={(t) => count(t, 1, (n) => backend.invoke('craft_change', { change: { makes: { item: id, count: n } } }))} /></div>
      <div class="row"><span class="grow">Métier</span><span class="mut">{s.job}</span></div>{/if}
    <div class="row"><span class="grow">Tes ventes</span><span class="mut right">{demand === undefined ? '' : sellsOrNot(demand)}</span></div>
    <button class="btn" onclick={() => openSite(itemPage(s!.item.id))}>Fiche DofusDB</button>
  </details>
{/if}

<style>
  .limit { width: 104px; flex: none; }
  .limit :global(input) { width: 100%; text-align: right; }
  .right { flex: 2; padding: 4px 0; text-align: right; }
  details .btn { margin-top: 6px; }
  .head { display: flex; align-items: start; gap: 8px; }
  h2 { flex: 1; margin: 6px 0 0; font-size: 18px; line-height: 1.25; }
  .sub { margin: 2px 0 6px; }
  .star { width: 30px; height: 30px; display: grid; place-items: center; }
  .star svg { width: 18px; height: 18px; fill: none; stroke: var(--mut); stroke-width: 1.8; stroke-linejoin: round; }
  .star[aria-pressed='true'] svg { fill: var(--ac); stroke: var(--ac); }
  .duel { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; margin: 10px 0 8px; }
  .duel.alone { grid-template-columns: 1fr; }
  .duel > div { padding: 7px 10px 8px; background: var(--field); transition: background .16s, color .16s; }
  .duel span { display: block; font-size: 13px; color: var(--mut); }
  .duel b { font-size: 21px; font-weight: 600; line-height: 1.25; }
  .duel .won { background: var(--h); color: var(--hink); }
  .duel .won span { color: inherit; font-weight: 600; }
  .duel .won .price { border-color: currentColor; color: inherit; }
  .decision { margin-bottom: 8px; }
  .gain { display: flex; align-items: center; gap: 6px; min-height: 24px; color: var(--mut); }
  .gain :global(.ic) { width: 16px; height: 16px; }
  .decision .gain b { font-size: 14px; }
  .best { color: var(--ac); }
  .gain .sells { margin-left: auto; }
  .decision .sells { display: block; padding: 0; }
  .decision b { display: block; font-size: 15px; font-weight: 600; }
</style>
