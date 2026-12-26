<script lang="ts">
  import { onDestroy } from 'svelte'
  import { backend } from '../api'
  import type { Ask, Fortune } from '../workshop'
  import { brief, kamas, signed } from './format'
  import { place, since } from './fortune'
  import { mouse } from './live.svelte'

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
  /** « 21 h 40 », et le jour si ce n'est pas aujourd'hui. */
  function when(s: number) {
    const d = new Date(s * 1000)
    const hour = `${d.getHours()} h ${String(d.getMinutes()).padStart(2, '0')}`
    return d.toDateString() === new Date().toDateString() ? hour : `${date(s)}, ${hour}`
  }
  /** Déjà répondu : ces questions ne reviennent pas en attendant la mise à jour. */
  let answered = $state.raw<number[]>([])
  const here = mouse()
  // Sous la souris, la question et la ligne de la banque attendent pour venir ou partir : rien ne bouge.
  // svelte-ignore state_referenced_locally
  let asks = $state.raw(f.asks)
  // svelte-ignore state_referenced_locally
  let bank = $state(f.vault > 0)
  $effect.pre(() => { if (!here.on) [asks, bank] = [f.asks, f.vault > 0] })
  let ask = $derived(asks.find((a) => !answered.includes(a.n)))
  /** La même, à jour. Le jeu y a répondu entre-temps : elle garde sa place, sans plus rien demander. */
  let current = $derived(f.asks.find((a) => a.n === ask?.n))
  /** Fait à l'instant : quelques secondes pour revenir en arrière. */
  let done = $state.raw<{ said: string; back: () => void; /** À la place de la ligne de la banque. */ bank: boolean } | null>(null)
  let late = $state(false)
  $effect(() => { if (late && !here.on) done = null })
  /** Le second clic d'un double clic ne touche à rien de ce qui vient d'apparaître. */
  let still = $state(false)
  let row = $state<HTMLElement>()
  let tall = $state(0)
  let soon: ReturnType<typeof setTimeout> | undefined
  let calm: ReturnType<typeof setTimeout> | undefined
  onDestroy(() => { clearTimeout(soon); clearTimeout(calm) })
  function told(said: string, bank: boolean, back: () => void) {
    ;[done, late] = [{ said, back, bank }, false]
    clearTimeout(soon)
    soon = setTimeout(() => (late = true), 10_000)
    still = true
    clearTimeout(calm)
    calm = setTimeout(() => (still = false), 700)
  }
  function settle({ n, amount }: Ask, banked: boolean) {
    tall = row?.offsetHeight ?? 0
    answered = [...answered, n]
    void backend.invoke('vault_settle', { n, banked })
    told(`${kamas(amount)} ${banked ? 'en banque' : 'dépensés'}`, false, () => {
      void backend.invoke('vault_settle', { n, banked: null })
      answered = answered.filter((a) => a !== n)
    })
  }
  function empty() {
    void backend.invoke('vault_empty')
    told('Banque remise à zéro', true, () => void backend.invoke('vault_refill'))
  }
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
{#if ask}<div class="ask" bind:this={row}><span class="grow" title="Sortis de son sac. Le jeu ne dit pas où."><span class="mut cut">{ask.name}, {when(ask.at)}</span><span class="cut"><b class="num">{kamas((current ?? ask).amount)}</b> en banque ?</span></span>
  <button class="btn" title="En banque" aria-label="Oui, en banque" disabled={still || !current} onclick={() => settle(current!, true)}>Oui</button><button class="btn" title="Dépensés" aria-label="Non, dépensés" disabled={still || !current} onclick={() => settle(current!, false)}>Non</button></div>{/if}
{#snippet undo()}<span>{done!.said}{#if !late}{' '}<button class="small-link" disabled={still} onclick={() => { done!.back(); done = null }}>Annuler</button>{/if}</span>{/snippet}
<!-- À la même place et de la même hauteur que la question : rien ne vient sous la souris. -->
{#if done && !done.bank && !ask}<p class="vault mut" style:min-height={`${tall}px`} role="status">{@render undo()}</p>{/if}
<!-- Une autre question a déjà pris la place : la ligne de la banque cède la sienne. -->
{#if done && (done.bank || ask)}<p class="vault mut" role="status">{@render undo()}</p>
{:else if bank}<p class="vault mut"><span title={`≈ ${kamas(f.vault)}`}>Kamas en banque : <b class="num">≈ {brief(f.vault)}</b> <button class="small-link" disabled={still} onclick={empty}>J'ai tout retiré</button></span></p>{/if}

<style>
  p { margin: 0; }
  .vault { display: flex; align-items: center; min-height: 24px; }
  .ask { display: flex; align-items: center; gap: 4px; height: 48px; padding: 0 6px 0 10px; background: var(--field); line-height: 1.3; }
  .ask b { font-size: 16px; font-weight: 600; }
  .ask .btn { flex: none; min-height: 32px; padding: 4px 12px; }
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
