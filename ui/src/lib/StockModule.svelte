<script lang="ts">
  import { untrack } from 'svelte'
  import { type AppState, backend } from '../api'
  import type { Round, Stash, StockRow } from '../workshop'
  import { rounds } from './after.svelte'
  import { stale } from './coef'
  import { copy, toast } from './CopyName.svelte'
  import { sells, slow } from './demand'
  import Facts from './Facts.svelte'
  import Few from './Few.svelte'
  import { ago, kamas, lots, percent, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import { jets } from './jets'
  import { readKept, writeKept } from './kept'
  import Line from './Line.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'
  import { old } from './marks'
  import NextStep from './NextStep.svelte'
  import { keeping } from './todo'
  import RoundPanel from './RoundPanel.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let stash = $state.raw<Stash | null>(null)
  const tour = rounds('sell', () => app)
  let round = $derived(tour.round)
  /** Objets que le joueur ne veut ni vendre ni briser. */
  let kept = $state.raw<number[]>(readKept())

  function keep(list: number[]) {
    kept = list
    writeKept(list)
  }
  $effect(() => {
    void live.count
    const wanted = kept
    void backend.invoke<Round | null>('round_get').then((r) => tour.follow(r ?? null))
    void untrack(() => keeping(app)).then((keep) => backend.invoke<Stash>('stock_advice', keep)).then((s) => { if (wanted === kept) stash = s ?? null })
  })
  function what(r: StockRow): string {
    if (r.outlet === 'crush') return 'À briser'
    if (r.item.equipment || !r.lots.length) return 'À vendre'
    const sold = r.lots.reduce((sum, [size, n]) => sum + size * n, 0)
    const how = r.lots[0][0] === 1 ? "à l'unité" : lots(r.lots)
    // Trop de lots, ou un reste plus petit que le plus petit lot en vente.
    return `À vendre ${how}${sold < r.quantity ? `, ${kamas(sold)} sur ${kamas(r.quantity)}` : ''}`
  }
  const where = (r: StockRow) => r.places.slice(0, 3).map((p) => `${p.bank ? `banque de ${p.name || '?'}` : p.name || '?'} (${kamas(p.count)})`).join(', ')
  /** Un personnage connu a de quoi vendre. */
  let ready = $derived(!!stash?.rows.some((r) => r.outlet === 'sell' && r.places.some((p) => p.name)))
  let error = $state('')
  async function sell() {
    error = ''
    try { await backend.invoke('round_sell', await keeping(app)) } catch (e) { error = String(e) }
    live.bump()
  }
  let opened = $state<string | number | null>(null)
  let aside = $derived(stash ? [stash.more && `${kamas(stash.more)} de moindre valeur`, stash.unpriced && `${kamas(stash.unpriced)} sans prix`, kept.length && plural(kept.length, 'gardé')].filter(Boolean).join(', ') : '')
</script>

<Frame title="Mon stock" state={app} pinned={app.settings.panels.stock.pinned}
  help="Après taxe, sans ce que tu portes ni ce qu'il faut pour tes courses. ≈ : prix moyen. Un objet lié ne se vend pas. Faire les ventes : le nom à chercher dans ton sac est copié, puis le suivant dès que l'objet est en vente. Ça suit le personnage devant.">
  {#if round?.who}<RoundPanel {round} state={app} bump={live.bump} />
  {:else if stash}
    {#if tour.next}<NextStep next={tour.next} />{/if}
    {#if stash.rows.length}<p class="sum"><b>Valeur</b><b class="num">{kamas(stash.total)}</b></p>{/if}
    {#if ready}<button class="btn main" onclick={sell}><Icon name="play" />Faire les ventes</button>{/if}
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
    <Few list={stash.rows} most={8} by={(r) => `${r.item.id}-${r.outlet}`}>
      {#snippet children(r)}
        <Line key={`${r.item.id}-${r.outlet}`} bind:opened icon={r.item.icon} name={r.item.name} count={`×${kamas(r.quantity)}`} value={`${r.estimated ? '≈ ' : ''}${kamas(r.value)}`} good
          line={what(r)} marks={[old(r.old)]} tag={r.outlet === 'crush' && stale(r.coef) ? 'à vérifier' : r.craft ? 'à crafter' : slow(r.demand)}>
          <Facts list={[
            ["Qui l'a", where(r)],
            ['Jets égaux', jets(r.jets)],
            ['Ventes', sells(r.demand), r.demand?.verdict === 'slow'],
            ['Mieux', r.craft && `Fabrique ${r.craft.name}, ${signed(r.craft.profit)} chacun, ${plural(r.craft.ready, 'faisable')}${slow(r.craft.demand) ? `, mais ${slow(r.craft.demand)}` : ''}`],
            ['Coefficient', r.coef && `${percent(r.coef.value)} ${ago(r.coef.at)}`, stale(r.coef)],
            ['Prudence', r.careful && 'Vendu plus cher en HDV'],
          ]} />
          <div class="do">
            <button class="btn" onclick={() => copy(r.item.name)}>Copier le nom</button>
            <button class="btn" aria-label={`Je garde : ${r.item.name}`} onclick={() => keep([...kept, r.item.id])}>Je garde</button>
            {#if r.craft}<button class="btn" onclick={() => backend.invoke('open_on', { id: 'craft', target: String(r.craft!.id) })}>{r.craft.name}</button>{/if}
          </div>
        </Line>
      {/snippet}
    </Few>
    {#if !stash.rows.length}<p class="empty"><b>{stash.unpriced || kept.length ? 'Rien à vendre' : 'Pas encore de stock'}</b></p>{/if}
    {#if !stash.rows.length && !stash.unpriced && !kept.length}<ListenHelp state={app} />{/if}
    {#if aside}<p class="mut">{aside}{#if kept.length}{' '}<button class="small-link" onclick={() => keep([])}>Ne plus garder</button>{/if}</p>{/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
</style>
