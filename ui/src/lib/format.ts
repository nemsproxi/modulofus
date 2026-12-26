const integer = new Intl.NumberFormat('fr-FR')
export const kamas = (n: number) => integer.format(n)
export const signed = (n: number) => (n > 0 ? '+' : n < 0 ? '−' : '') + integer.format(Math.abs(n))
const compact = new Intl.NumberFormat('fr-FR', { notation: 'compact', maximumFractionDigits: 1 })
/** « 12,3 M » pour une case étroite. */
export const brief = (n: number) => (n < 10_000_000 ? kamas(n) : compact.format(n))
/** « 212,5 % ». */
export const percent = (n: number) => `${new Intl.NumberFormat('fr-FR', { maximumFractionDigits: n < 100 ? 1 : 0 }).format(n)} %`
/** Nombre moyen de runes. */
export const runes = (n: number) => new Intl.NumberFormat('fr-FR', { maximumFractionDigits: n < 10 ? 2 : 0 }).format(n)
export const plural = (n: number, word: string, many = `${word}s`) => `${kamas(n)} ${n > 1 ? many : word}`

/** Prix tapé par le joueur. `null` : champ vide. `undefined` : illisible. */
export function parsePrice(text: string): number | null | undefined {
  const t = text.toLowerCase().replace(/\s/g, '')
  if (!t) return null
  // 1.200 ou 1.200.000 : séparateurs de milliers
  if (/^\d{1,3}(\.\d{3})+$/.test(t)) return Number(t.replaceAll('.', ''))
  const m = /^(\d+(?:[.,]\d+)?)([km]?)$/.exec(t)
  if (!m) return undefined
  const value = Number(m[1].replace(',', '.')) * { '': 1, k: 1e3, m: 1e6 }[m[2] as '' | 'k' | 'm']
  const whole = Math.round(value)
  return whole > 0 && Math.abs(value - whole) < 1e-6 ? whole : undefined
}

/** Entier entre deux bornes. `null` : refusé. Champ vide : zéro. */
export function parseCount(text: string, min = 0, max = 100_000): number | null {
  const n = Number(text.replace(/\s/g, '') || 0)
  return Number.isInteger(n) && n >= min && n <= max ? n : null
}

export function ago(at: number, now = Date.now() / 1000): string {
  const s = Math.max(0, now - at)
  if (s < 60) return "à l'instant"
  if (s < 3600) return `il y a ${Math.floor(s / 60)} min`
  if (s < 86400) return `il y a ${Math.floor(s / 3600)} h`
  return `il y a ${Math.floor(s / 86400)} j`
}

export const lots = (list: [number, number][]) => list.map(([size, n]) => `${kamas(n)} × ${kamas(size)}`).join(', ')
