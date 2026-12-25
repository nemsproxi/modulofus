/** Durées mesurées en jeu, pour ramener un gain à l'heure. */
const KEY = 'paces'
const KEPT = 5
/** Plus court : un clic de trop. Plus long : une pause. */
const [LEAST, MOST] = [20_000, 2 * 3_600_000]

function all(): Record<string, number[]> {
  try { return JSON.parse(localStorage.getItem(KEY) ?? '{}') } catch { return {} }
}
/** Note une durée. Rend faux si elle n'est pas crédible. */
export function note(what: string, ms: number): boolean {
  if (!(ms >= LEAST && ms <= MOST)) return false
  const paces = all()
  paces[what] = [...(paces[what] ?? []), Math.round(ms)].slice(-KEPT)
  try { localStorage.setItem(KEY, JSON.stringify(paces)) } catch { return false }
  return true
}
export function forget(what: string) {
  const { [what]: _, ...rest } = all()
  try { localStorage.setItem(KEY, JSON.stringify(rest)) } catch { /* sans gravité */ }
}
/** Durée moyenne des derniers essais, et leur nombre. */
export function pace(what: string): { ms: number; tries: number } | null {
  const list = all()[what]
  return Array.isArray(list) && list.length ? { ms: list.reduce((s, n) => s + n, 0) / list.length, tries: list.length } : null
}
export const hourly = (gain: number, ms: number) => Math.round((gain * 3_600_000) / ms)
export const clock = (ms: number) => {
  const s = Math.round(ms / 1000)
  return s >= 3600 ? `${Math.floor(s / 3600)} h ${String(Math.floor((s % 3600) / 60)).padStart(2, '0')}` : `${Math.floor(s / 60)} min ${String(s % 60).padStart(2, '0')}`
}
