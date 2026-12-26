<script lang="ts">
  import { backend } from '../api'
  import type { Fortune } from '../workshop'
  import { brief, kamas, signed } from './format'
  import { place, since } from './fortune'
  import Icon from './Icon.svelte'

  let { fortune: f }: { fortune: Fortune } = $props()
  const about = (rough: boolean) => (rough ? '≈ ' : '')
  const [W, H] = [304, 76]
  let dots = $derived(place(f.curve, W, H))
  /** Jour regardé. Vide : aujourd'hui. */
  let looked = $state<number | null>(null)
  let last = $derived(f.curve.length - 1)
  let at = $derived(Math.min(looked ?? last, last))
  const date = (s: number) => new Date(s * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short' })
  let said = $derived(at === last ? "Aujourd'hui" : date(f.curve[at].at))
  const settle = (banked: boolean) => void backend.invoke('vault_settle', { banked })
  function follow(e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const x = ((e.clientX - box.left) / box.width) * W
    looked = dots.reduce((best, d, i) => (Math.abs(d.x - x) < Math.abs(dots[best].x - x) ? i : best), 0)
  }
</script>

<h3>Fortune</h3>
<p class="big num" data-testid="fortune">{about(f.rough)}{kamas(f.total)}</p>
{#if f.gains.length}<p class="gains">{#each f.gains as g (g.days)}<span title={`${signed(g.amount)} kamas`}><b class={['num', { gain: g.amount > 0 }]}>{about(g.rough)}{signed(g.amount)}</b> <span class="mut">{since(g.days)}</span></span>{/each}</p>{/if}
{#if dots.length > 1}
  <div class="chart" role="presentation" onpointermove={follow} onpointerleave={() => (looked = null)}>
    <svg viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
      {#each dots.slice(1) as d, i (i)}<line x1={dots[i].x} y1={dots[i].y} x2={d.x} y2={d.y} class={{ gap: d.gap }} />{/each}
      {#if at !== last}<line class="cross" x1={dots[at].x} x2={dots[at].x} y1="0" y2={H} />{/if}
      <circle cx={dots[at].x} cy={dots[at].y} r="4.5" />
    </svg>
    <input type="range" aria-label="Fortune jour par jour" min="0" max={last} value={at} aria-valuetext={`${said} : ${about(f.curve[at].rough)}${kamas(f.curve[at].total)}`}
      oninput={(e) => (looked = Number(e.currentTarget.value))} onblur={() => (looked = null)} />
  </div>
  <p class="axis mut"><span>{at === last ? date(f.curve[0].at) : ''}</span><span>{said}{#if at !== last}{' '}<b class="num">{about(f.curve[at].rough)}{kamas(f.curve[at].total)}</b>{/if}</span></p>
{/if}
<div class="tiles">
  {#each [['Kamas', f.kamas], ['Stock', f.stock], ['En vente', f.sale]] as const as [name, n] (name)}<div title={kamas(n)}><span>{name}</span><b>{brief(n)}</b></div>{/each}
</div>
{#if f.unsure}<p class="vault"><span class="grow" title="Sortis de ton sac. Le jeu ne dit pas où.">Mis en banque ? <b class="num">{kamas(f.unsure)}</b></span>
  <button class="x" title="Oui, en banque" aria-label="Oui, en banque" onclick={() => settle(true)}><Icon name="check" /></button><button class="x" title="Non, dépensés" aria-label="Non, dépensés" onclick={() => settle(false)}><Icon name="close" /></button></p>{/if}
{#if f.vault}<p class="vault mut"><span title={`≈ ${kamas(f.vault)}`}>Kamas en banque : <b class="num">≈ {brief(f.vault)}</b></span>
  <button class="x" title="J'ai tout retiré" aria-label="J'ai tout retiré" onclick={() => backend.invoke('vault_empty')}><Icon name="check" /></button></p>{/if}

<style>
  p { margin: 0; }
  .vault { display: flex; align-items: center; justify-content: space-between; }
  .big { font-size: 26px; font-weight: 600; line-height: 1.2; }
  .gains { display: flex; flex-wrap: wrap; gap: 2px 14px; margin: 2px 0 6px; }
  .gains b { font-weight: 600; }
  .gain { color: var(--ac); }
  .chart { position: relative; cursor: crosshair; touch-action: none; }
  svg { display: block; width: 100%; overflow: visible; }
  line { stroke: var(--ac); stroke-width: 2; stroke-linecap: round; }
  /* Aucun relevé entre ces deux jours. */
  .gap { stroke-dasharray: 1 6; opacity: .7; }
  .cross { stroke: var(--edge); stroke-width: 1; }
  circle { fill: var(--ac); stroke: var(--bg); stroke-width: 2; }
  /* La souris suit la courbe ; le clavier, ce curseur. */
  input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; padding: 0; opacity: 0; pointer-events: none; }
  .chart:has(:focus-visible) { outline: 2px solid var(--ac); outline-offset: 3px; border-radius: 3px; }
  .axis { display: flex; justify-content: space-between; min-height: 20px; }
  .axis b { color: var(--ink); font-weight: 600; }
</style>
