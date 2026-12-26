<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Stash, StockRow } from '../workshop'
  import { coefOf } from './coef'
  import CopyName, { toast } from './CopyName.svelte'
  import { sells } from './demand'
  import { kamas, lots, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import ItemPic from './ItemPic.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let stash = $state.raw<Stash | null>(null)
  /** Objets que le joueur ne veut ni vendre ni briser. */
  let kept = $state.raw<number[]>(read())

  function read(): number[] { try { return JSON.parse(localStorage.getItem('gardes') ?? '[]') } catch { return [] } }
  function keep(list: number[]) {
    kept = list
    try { localStorage.setItem('gardes', JSON.stringify(list)) } catch { /* choix perdu à la fermeture, sans gravité */ }
  }
  $effect(() => {
    void live.count
    const wanted = kept
    void backend.invoke<Stash>('stock_advice', { kept: wanted }).then((s) => { if (wanted === kept) stash = s ?? null })
  })
  function what(r: StockRow): string {
    if (r.outlet === 'crush') return r.coef ? `À briser, ${coefOf(r.coef)}` : 'À briser'
    if (r.item.equipment || !r.lots.length) return 'À vendre'
    const sold = r.lots.reduce((sum, [size, n]) => sum + size * n, 0)
    const how = r.lots[0][0] === 1 ? "à l'unité" : `en ${lots(r.lots)}`
    // Trop de lots, ou un reste plus petit que le plus petit lot en vente.
    return `À vendre ${how}${sold < r.quantity ? `, ${kamas(sold)} sur ${kamas(r.quantity)}` : ''}`
  }
  const where = (r: StockRow) => r.places.slice(0, 3).map((p) => `${p.bank ? `banque de ${p.name || '?'}` : p.name || '?'} (${kamas(p.count)})`).join(', ')
  const notes = (r: StockRow) => [where(r), r.careful && 'Vendu plus cher en HDV, calcul prudent', r.old && 'Prix anciens',
    r.outlet === 'sell' && r.coef && `Peut-être mieux à briser : ${coefOf(r.coef)}, à vérifier`].filter(Boolean)
</script>

<Frame title="Mon stock" state={app} pinned={app.settings.panels.stock.pinned}>
  {#if stash}
    {#if stash.rows.length}<p class="sum"><b>Ce que tu peux en tirer</b><b class="num">{kamas(stash.total)}</b></p>{/if}
    {#each stash.rows as r (`${r.item.id}-${r.outlet}`)}
      <div class="thing">
        <ItemPic icon={r.item.icon} size={28} />
        <span><CopyName name={r.item.name} /> <span class="mut">× {kamas(r.quantity)}</span></span>
        <b class="num gain">{r.estimated ? '≈ ' : ''}{kamas(r.value)}</b>
        <span class="mut">{what(r)}</span>
        <span class="mut where">{#each notes(r) as note, i (i)}{#if i}<br />{/if}{note}{/each}{#if sells(r.demand)}<br /><span class={{ slow: r.demand!.verdict === 'slow' }}>{sells(r.demand)}</span>{/if}</span>
        <button class="small-link" aria-label={`Je garde : ${r.item.name}`} onclick={() => keep([...kept, r.item.id])}>Je garde</button>
        {#if r.craft}<span class="wide">Mieux : fabrique <button class="small-link" onclick={() => backend.invoke('open_on', { id: 'craft', target: String(r.craft!.id) })}>{r.craft.name}</button>,
            {signed(r.craft.profit)} chacun, {plural(r.craft.ready, 'faisable')}{r.craft.demand?.verdict === 'slow' ? ', mais les tiens se vendent mal' : ''}</span>{/if}
      </div>
    {:else}
      {#if !stash.unpriced && !kept.length}<p class="empty"><b>Ton stock arrive tout seul</b>En entier avec l'écoute réseau quand tu ouvres l'HDV, sinon objet par objet quand tu regardes leur fiche.</p>
        <ListenHelp state={app} />
      {:else}<p class="empty">Rien à vendre pour l'instant.</p>{/if}
    {/each}
    {#if stash.more}<p class="mut">Et {plural(stash.more, 'autre')} de moindre valeur.</p>{/if}
    {#if stash.unpriced}<p class="mut">{plural(stash.unpriced, 'objet')} sans prix connu.</p>{/if}
    {#if kept.length}<p class="mut">{plural(kept.length, 'objet gardé', 'objets gardés')}. <button class="small-link" onclick={() => keep([])}>Tout revoir</button></p>{/if}
    {#if stash.rows.length}<p class="mut">Après taxe. Ce que tu portes et ce qu'il faut pour tes courses ne sont pas comptés. ≈ : d'après le prix moyen. Un objet lié ne se vend pas.</p>{/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .thing { display: grid; grid-template-columns: 28px 1fr auto; gap: 0 8px; padding: 7px 0; border-bottom: 1px solid var(--line); }
  .gain { color: var(--ac); text-align: right; }
  .thing > .small-link { grid-area: 2 / 3; align-self: start; }
  .thing > .where { grid-row: 3; grid-column: 2 / -1; }
  .thing > :global(.pic) { grid-row: 1 / span 2; margin-top: 3px; }
  .wide { grid-column: 2 / -1; font-size: 13px; }
  .slow { color: var(--warn); }
</style>
