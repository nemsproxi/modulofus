import type { Offer } from '../workshop'

/** Découpe qui rapporte le plus. Les lots s'emboîtent (1, 10, 100, 1000) : on choisit donc taille par taille. */
export function bestSale(quantity: number, offers: Pick<Offer, 'lot' | 'price'>[]): { lots: [number, number][]; total: number; left: number } {
  /** Meilleure façon de vendre exactement un lot de cette taille. */
  let best = { value: 0, size: 0, lot: 0 }
  const ways = [1, 10, 100, 1000].map((lot) => {
    const direct = offers.find((o) => o.lot === lot)?.price ?? 0
    const split = best.size ? best.value * (lot / best.size) : 0
    if (direct && direct >= split) best = { value: direct, size: lot, lot }
    else if (split) best = { value: split, size: lot, lot: best.lot }
    return { ...best, at: lot }
  })
  const counts = new Map<number, number>()
  let left = quantity
  let total = 0
  for (const { value, size, lot, at } of ways.reverse()) {
    if (!size || size !== at) continue
    const n = Math.floor(left / size)
    if (!n) continue
    counts.set(lot, (counts.get(lot) ?? 0) + (n * size) / lot)
    total += n * value
    left -= n * size
  }
  return { lots: [...counts].sort((a, b) => b[0] - a[0]), total, left }
}
