import type { Fortune } from '../workshop'

const DAY = 86_400
/** « depuis hier », ou le vrai nombre de jours s'il n'y a pas eu de relevé hier. */
export const since = (days: number) => (days === 1 ? 'depuis hier' : `en ${days} jours`)

/** Place de chaque jour sur la courbe, à l'échelle du temps. `gap` : aucun relevé juste avant. */
export function place(curve: Fortune['curve'], w: number, h: number) {
  const pad = 6
  const totals = curve.map((d) => d.total)
  const [low, high] = [Math.min(...totals), Math.max(...totals)]
  const [first, last] = [curve[0]?.at ?? 0, curve.at(-1)?.at ?? 0]
  return curve.map((d, i) => ({
    x: pad + (last > first ? (d.at - first) / (last - first) : 1) * (w - 2 * pad),
    y: high > low ? h - pad - ((d.total - low) / (high - low)) * (h - 2 * pad) : h / 2,
    // Les jours sont notés à midi, aujourd'hui à l'heure qu'il est.
    gap: i > 0 && d.at - curve[i - 1].at > 1.6 * DAY,
  }))
}
