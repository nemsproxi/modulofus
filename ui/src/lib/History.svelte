<script lang="ts">
  import type { Reading } from '../workshop'
  import { kamas } from './format'

  let { readings }: { readings: Reading[] } = $props()
  const W = 280, H = 64, PAD = 6
  let hover = $state<number | null>(null)

  /** Lot le plus souvent relevé : mélanger les lots rendrait la courbe trompeuse. */
  let lot = $derived.by(() => {
    const count = new Map<number, number>()
    for (const r of readings) if (r.price !== null) count.set(r.lot, (count.get(r.lot) ?? 0) + 1)
    return [...count].sort((a, b) => b[1] - a[1] || a[0] - b[0])[0]?.[0] ?? null
  })
  let data = $derived(readings.flatMap((r) => (r.lot === lot && r.price !== null ? [{ at: r.at, price: r.price }] : [])))
  let points = $derived.by(() => {
    const prices = data.map((d) => d.price), times = data.map((d) => d.at)
    const [low, high] = [Math.min(...prices), Math.max(...prices)]
    const [first, last] = [Math.min(...times), Math.max(...times)]
    return data.map((d) => ({
      ...d,
      x: last === first ? W / 2 : PAD + ((d.at - first) / (last - first)) * (W - 2 * PAD),
      y: high === low ? H / 2 : H - PAD - ((d.price - low) / (high - low)) * (H - 2 * PAD),
    }))
  })
  let range = $derived([Math.min(...data.map((d) => d.price)), Math.max(...data.map((d) => d.price))])
  let shown = $derived(points[hover ?? points.length - 1])
  const date = (at: number) => new Date(at * 1000).toLocaleString('fr-FR', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })

  function move(e: PointerEvent) {
    const box = (e.currentTarget as Element).getBoundingClientRect()
    const x = ((e.clientX - box.left) / box.width) * W
    hover = points.reduce((best, p, i) => (Math.abs(p.x - x) < Math.abs(points[best].x - x) ? i : best), 0)
  }
</script>

{#if points.length > 1}
  <figure>
    <figcaption class="mut">
      <span>{lot === 0 ? 'Prix moyen' : lot === 1 ? "Prix à l'unité" : `Lot de ${lot}`}, de {kamas(range[0])} à {kamas(range[1])}</span>
      <span class="now">{kamas(shown.price)}, {date(shown.at)}</span>
    </figcaption>
    <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`Évolution du prix sur ${points.length} relevés`}
      onpointermove={move} onpointerleave={() => (hover = null)}>
      <polyline points={points.map((p) => `${p.x},${p.y}`).join(' ')} />
      {#if hover !== null}<line x1={shown.x} x2={shown.x} y1="0" y2={H} />{/if}
      <circle cx={shown.x} cy={shown.y} r="4" />
    </svg>
    <details>
      <summary class="mut">Tous les relevés</summary>
      <table><tbody>
        {#each [...points].reverse().slice(0, 50) as p, i (i)}<tr><td class="mut">{date(p.at)}</td><td>{kamas(p.price)}</td></tr>{/each}
      </tbody></table>
    </details>
  </figure>
{/if}

<style>
  figure { margin: 8px 0 0; }
  figcaption { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0 8px; }
  .now { color: var(--ink); }
  svg { display: block; width: 100%; height: auto; margin: 4px 0; touch-action: none; }
  polyline { fill: none; stroke: var(--ac); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
  line { stroke: var(--mut); stroke-width: 1; }
  circle { fill: var(--ac); stroke: var(--bar); stroke-width: 2; }
  summary { cursor: pointer; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  td:last-child { text-align: right; font-variant-numeric: tabular-nums; }
</style>
