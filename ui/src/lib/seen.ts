/** Dernières fiches ouvertes, la plus récente d'abord. */
const KEPT = 5
export function lastSeen<T extends string | number>(key: string): T[] {
  try { const l = JSON.parse(localStorage.getItem(key) ?? '[]'); return Array.isArray(l) ? l : [] } catch { return [] }
}
export function remember<T extends string | number>(key: string, value: T): T[] {
  const list = [value, ...lastSeen<T>(key).filter((v) => v !== value)].slice(0, KEPT)
  try { localStorage.setItem(key, JSON.stringify(list)) } catch { /* perdu à la fermeture, sans gravité */ }
  return list
}
