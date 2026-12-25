<script lang="ts">
  import { backend } from '../api'
  import type { Sheet } from '../workshop'
  import CopyName from './CopyName.svelte'
  import { ago, kamas, lots, signed } from './format'
  import { changes } from './live.svelte'
  import PriceEditor from './PriceEditor.svelte'

  let { id, oldAfter }: { id: number; oldAfter: number } = $props()
  const live = changes()
  let s = $state.raw<Sheet | null>(null)
  let editing = $state<number | null>(null)

  $effect(() => {
    void live.count
    const wanted = id
    void backend.invoke<Sheet | null>('craft_sheet', { id: wanted }).then((r) => { if (wanted === id) s = r })
  })
  const edit = (item: number) => (editing = editing === item ? null : item)

  async function basket(input: HTMLInputElement) {
    const quantity = Number(input.value.replace(/\s/g, '') || 0)
    if (!Number.isSafeInteger(quantity) || quantity < 0) { input.value = String(s!.inBasket); return }
    if (quantity !== s!.inBasket) { await backend.invoke('craft_set_basket', { id, quantity }); live.bump() }
  }
  async function follow() {
    await backend.invoke('craft_follow', { id, on: !s!.followed })
    live.bump()
  }
</script>

{#if s}
  <div class="head">
    <h2 aria-label={s.item.name}><CopyName name={s.item.name} /></h2>
    <button class="star" aria-label="Suivre" aria-pressed={s.followed} title="Suivre dans le classement" onclick={follow}>
      <svg viewBox="0 0 24 24"><path d="M12 3l2.8 5.9 6.2.8-4.6 4.4 1.2 6.4-5.6-3.1-5.6 3.1 1.2-6.4L3 9.7l6.2-.8z" /></svg>
    </button>
  </div>
  <p class="mut sub">{s.item.kind}, niveau {s.item.level}{s.craftable ? `, ${s.job}` : ''}</p>
  {#if !s.feasible}<p class="warn">Tes métiers ne permettent pas de fabriquer cet objet.</p>{/if}

  {#each s.ingredients as { item, quantity, cost } (item.id)}
    <div class="row">
      <span class="grow">{kamas(quantity)} × <CopyName name={item.name} /></span>
      {#if cost.craft}<span class="tag">à crafter</span>{/if}
      <button class={['price', { none: cost.missing > 0, old: cost.old }]} aria-label={`Prix de ${item.name}`} aria-expanded={editing === item.id}
        title={cost.missing ? 'Ajouter un prix' : [lots(cost.lots) && `Lots : ${lots(cost.lots)}`, cost.oldest && ago(cost.oldest)].filter(Boolean).join(', ')}
        onclick={() => edit(item.id)}>{cost.missing ? 'prix ?' : `${cost.estimated ? '≈ ' : ''}${kamas(cost.total)}`}</button>
    </div>
    {#if editing === item.id}<PriceEditor id={item.id} saved={live.bump} />{/if}
  {/each}

  {#if s.craftable}
    <div class="row" data-testid="total"><b class="grow">Coût du craft</b>
      <b class="num">{s.craft.missing ? 'incomplet' : `${s.craft.estimated ? '≈ ' : ''}${kamas(s.craft.total)}`}</b></div>
  {/if}
  <div class="row"><span class="grow">Prix HDV</span>
    <button class={['price', { none: !s.price, old: s.priceOld }]} aria-label={`Prix de ${s.item.name}`} aria-expanded={editing === s.item.id}
      onclick={() => edit(s!.item.id)}>{s.price ? `${s.priceEstimated ? '≈ ' : ''}${kamas(s.price.price)}` : 'prix ?'}</button></div>
  {#if editing === s.item.id}<PriceEditor id={s.item.id} saved={live.bump} />{/if}

  {#if s.craftable}
    <div class={['decision', s.decision]} data-testid="decision">
      {#if s.decision === 'incomplete'}<span>Il manque {kamas(s.craft.missing)} prix d'ingrédient</span>
      {:else if s.decision === 'noPrice'}<span>Ajoute le prix HDV pour comparer</span>
      {:else}<span>{s.decision === 'craft' ? 'Crafter' : 'Acheter'}</span>
        <span>{kamas(Math.abs(s.saving!))} {s.saving === 0 ? 'de différence' : "d'économie"}</span>{/if}
    </div>
    {#if s.profit !== null}
      <p class="mut sub">Revente : {signed(s.profit)} kamas après taxe{s.margin !== null ? ` (${signed(Math.round(s.margin / 100))} %)` : ''}</p>
    {/if}
    {#if s.craft.estimated || s.priceEstimated}<p class="mut sub">≈ : prix moyen, faute d'offre relevée</p>{/if}
    {#if s.craft.old || s.priceOld}<p class="warn">Au moins un prix date de plus de {oldAfter} h</p>{/if}
    <label class="row"><span class="grow">À crafter</span>
      <input inputmode="numeric" autocomplete="off" aria-label="À crafter" value={s.inBasket || ''} placeholder="0"
        onkeydown={(e) => e.key === 'Enter' && basket(e.currentTarget)} onblur={(e) => basket(e.currentTarget)} /></label>
  {/if}
{/if}

<style>
  .head { display: flex; align-items: start; gap: 8px; }
  h2 { flex: 1; margin: 6px 0 0; font-size: 18px; line-height: 1.25; }
  .sub { margin: 2px 0 6px; }
  .star { width: 30px; height: 30px; display: grid; place-items: center; }
  .star svg { width: 18px; height: 18px; fill: none; stroke: var(--mut); stroke-width: 1.8; stroke-linejoin: round; }
  .star[aria-pressed='true'] svg { fill: var(--ac); stroke: var(--ac); }
  input { width: 72px; }
  .decision { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0 12px; margin: 8px 0 6px; padding: 9px 12px; border-radius: 4px; font-weight: 750; font-size: 16px; border: 1px solid var(--edge); }
  .decision.craft { background: var(--ac); color: var(--ac-ink); }
  .decision.buy { background: #eef0e2; color: #20251f; }
  .decision.incomplete, .decision.noPrice { font-size: 14px; font-weight: 600; }
</style>
