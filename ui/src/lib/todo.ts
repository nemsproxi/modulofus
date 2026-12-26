import { type AppState, backend, type ModuleId } from '../api'
import type { Purse, Step } from '../workshop'
import { almanaxDay, crew } from './almanax'
import type { Desk } from './desk'
import { kamas, plural } from './format'
import { readKept } from './kept'

/** Offrande du jour, si quelqu'un doit encore la faire. */
export async function offering(app: AppState) {
  if (!app.settings.panels.almanax.enabled) return null
  const today = almanaxDay(new Date())
  const [{ default: data }, desk, purse] = await Promise.all([import('../data/almanax.json'), backend.invoke<Desk>('desk_get'), backend.invoke<Purse>('purse_get')])
  const day = (data.days as [string, number, string, number, string, string, number][]).find((d) => d[0] === today)
  const { team, done } = crew(app, desk, purse, today)
  // Sans personnage connu, un seul la fait.
  const heads = team.length ? team.length - done.size : 1
  return day && heads ? { item: day[1], quantity: day[3], reward: day[6], heads } : null
}

/** Ce qui n'est pas à vendre : les objets gardés, et l'offrande du jour. */
export const keeping = async (app: AppState) => ({ kept: readKept(), offering: await offering(app) })

/** Au plus cinq choses, la plus payante par geste en premier. */
export async function todo(app: AppState): Promise<Step[]> {
  return (await backend.invoke<Step[]>('todo_get', await keeping(app))) ?? []
}

const swing = (s: Step) => (s.swing === null ? '' : `, ${s.swing > 0 ? '+' : '−'}${Math.abs(s.swing)} %`)
const lines: Record<Step['kind'], (s: Step) => string> = {
  back: (s) => `${plural(s.count, 'lot')} à remettre en vente`,
  behind: (s) => plural(s.count, 'lot dépassé', 'lots dépassés'),
  sell: (s) => `Vends${swing(s)}`,
  craft: () => 'Fabrique, tu as tout',
  crush: () => 'Fabrique et brise, tu as tout',
  almanax: () => 'Offrande du jour',
  buy: (s) => `Achète${swing(s)}`,
}
const grouped = (s: Step) => s.kind === 'back' || s.kind === 'behind'
/** Ce qu'une ligne montre. */
export const show = (s: Step) => ({
  name: s.others ? `${s.item.name} et ${plural(s.others, 'autre')}` : s.item.name,
  count: !grouped(s) && s.count > 1 ? `×${kamas(s.count)}` : '',
  line: lines[s.kind](s),
  // Un gain a son signe, une vente dit ce qu'elle fait rentrer.
  value: s.value === null ? '' : `${grouped(s) || s.kind === 'sell' ? '' : '+'}${kamas(s.value)}`,
})

/** Module où ça se fait : son dessin dit le geste, sa couleur est celle de la barre. */
export const places: Record<Step['kind'], ModuleId> = { back: 'sell', behind: 'sell', sell: 'stock', craft: 'craft', crush: 'crush', almanax: 'almanax', buy: 'deals' }
/** Ouvre le bon endroit, sur le bon objet. Pour une vente, la tournée commence par cet objet. */
export async function run(s: Step, app: AppState) {
  // En banque, il n'est dans aucun sac : Mon stock dit où le prendre.
  if (s.kind === 'sell') await backend.invoke('round_sell', { ...(await keeping(app)), first: s.item.id }).catch(() => {})
  await backend.invoke('open_on', { id: places[s.kind], target: s.kind === 'craft' || s.kind === 'crush' || s.kind === 'buy' ? String(s.item.id) : '' })
}
