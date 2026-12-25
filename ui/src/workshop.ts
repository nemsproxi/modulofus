/** Mêmes formes que `crates/core/src/workshop.rs`. `ui/src/test/demo.json` en contient de vrais exemples. */
export interface Item { id: number; name: string; level: number; kind: string; icon: number; equipment: boolean; craftable: boolean }
export interface Offer { lot: number; price: number; at: number }
export interface Cost {
  total: number; craft: boolean; estimated: boolean; missing: number; old: boolean; oldest: number | null; lots: [number, number][]
  surplus: number; suspicious: boolean; uncompared: boolean; blocked: boolean
}
export interface Line { item: Item; quantity: number; cost: Cost }
export interface Sheet {
  item: Item; craftable: boolean; job: string; feasible: boolean; ingredients: Line[]; craft: Cost
  price: Offer | null; priceEstimated: boolean; priceOld: boolean; priceSuspicious: boolean
  decision: 'craft' | 'buy' | 'incomplete' | 'noPrice'
  saving: number | null; profit: number | null; margin: number | null
  offers: Offer[]; average: Offer | null; toVerify: number[]; followed: boolean; inBasket: number; makes: number
}
export interface Reading { item: number; lot: number; price: number | null; at: number }
export interface Count { item: Item; quantity: number; feasible: boolean }
export interface Shopping {
  basket: Count[]; buy: Line[]; craft: Count[]; total: number; estimated: boolean; missing: number; old: boolean; suspicious: boolean
  stock: Record<string, number>; inStock: Count[]
}
export interface JobGoal { job: number; from: number; to: number; resale: boolean; cap: number }
export interface JobView {
  goal: JobGoal; steps: { item: Item; count: number; from: number; to: number }[]
  reached: number; cost: number; resale: number; resaleEstimated: boolean; suspicious: boolean; old: boolean; estimated: boolean; incomplete: number
  toCheck: { item: Item; recipes: number }[]
}
export type Change = { tax: number } | { oldAfter: number } | { onlyMyJobs: boolean } | { jobLevel: { job: number; level: number } }
  | { makes: { item: number; count: number } } | { goal: Partial<JobGoal> } | 'clearBasket' | 'clearStock'
export interface Prefs {
  followed: number[]; basket: Record<string, number>; stock: Record<string, number>; yields: Record<string, number>
  tax: number; oldAfter: number; onlyMyJobs: boolean; jobLevels: Record<string, number>; server: string; job: JobGoal
}
