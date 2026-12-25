/** Chance de retirer un PA ou un PM, d'après la formule des joueurs : entre 10 et 90 %. */
export const chance = (removal: number, dodge: number, left: number, max: number) =>
  left <= 0 || max <= 0 ? 0 : Math.min(0.9, Math.max(0.1, (removal / Math.max(1, dodge)) * (left / max) * 0.5))

/** Points retirés en moyenne par un sort qui en vise `tries`, et chance d'en retirer au moins un. */
export function removed(removal: number, dodge: number, max: number, tries: number): { mean: number; any: number } {
  // Chaque point retiré rend le suivant plus difficile : on suit la probabilité de chaque nombre de points retirés.
  let odds = [1]
  for (let i = 0; i < tries; i++) {
    const next = Array<number>(odds.length + 1).fill(0)
    odds.forEach((p, gone) => {
      const hit = chance(removal, dodge, max - gone, max)
      next[gone] += p * (1 - hit)
      next[gone + 1] += p * hit
    })
    odds = next
  }
  return { mean: odds.reduce((s, p, n) => s + p * n, 0), any: 1 - odds[0] }
}
