import type { AppState, ModuleId } from '../api'
import type { Round } from '../workshop'
import { parseDuration, spoken } from './desk'
import type { IconName } from './icons'
import { groups } from './modules'
import { fold } from './world'

/** Ce que la recherche sait faire en plus de trouver. */
export type Does =
  | { open: ModuleId; target?: string }
  /** Dans la fenêtre principale : un tiroir, et l'endroit à y montrer. */
  | { drawer: string }
  | { activate: number }
  | { timer: { text: string; seconds: number } }
  | { round: 'buy' | 'sell' | 'check' | 'skip' | 'stop' }
  /** Écrit la suite à la place du joueur. */
  | { type: string }
export interface Action {
  id: string; name: string; detail: string; icon: IconName; group: string; does: Does
  /** Nom court sur un bouton. */
  short?: string
  /** Autres mots qui y mènent. */
  words: string
}

const CLOCKS = ['minuteur', 'timer', 'chrono']
const clock = (word: string) => word.length > 2 && CLOCKS.some((c) => c.startsWith(word))
/** « minuteur 10 », « minuteur 1h30 enclos », « 10 min ». `null` : ce n'est pas une durée. */
export function readTimer(query: string): { text: string; seconds: number } | null {
  const said = query.trim().split(/\s+/)
  const named = clock(fold(said[0]))
  const parts = named ? said.slice(1) : said
  const all = parseDuration(parts.join(' '))
  // Sans le mot, un nombre seul n'est pas une durée.
  if (!named) return all && /\d\s*(h|m|min|mn|s)\b|\dh\d/i.test(query) ? { text: 'Minuteur', seconds: all } : null
  for (let n = parts.length; n > 0; n--) {
    for (const [time, name] of [[parts.slice(0, n), parts.slice(n)], [parts.slice(-n), parts.slice(0, -n)]]) {
      const seconds = parseDuration(time.join(' '))
      if (seconds) return { text: name.join(' ').slice(0, 200) || 'Minuteur', seconds }
    }
  }
  return null
}
const timer = (text: string, seconds: number): Action => ({ id: `t${seconds}`, name: `Minuteur ${spoken(seconds)}`, detail: text === 'Minuteur' ? '' : text, icon: 'timers', group: 'outils', does: { timer: { text, seconds } }, words: '' })

const MORE: Partial<Record<ModuleId, string>> = {
  craft: 'fiche', ideas: 'crafter', deals: 'acheter', stock: 'inventaire banque', trades: 'hdv absence vendu', sell: 'vendre', session: 'fortune kamas', crush: 'briser runes coefficient',
  travel: 'zaap travel', harvest: 'ressources', almanax: 'offrande', windows: 'multicompte clic personnages', notes: 'taches', timers: 'minuteur timer chrono alarme',
}
/** Chaque fenêtre et chaque onglet, par son nom. */
const places: Action[] = groups.flatMap((g) => g.panes.flatMap((p) => {
  const one = (id: ModuleId, name: string, detail: string, words: string): Action => ({ id: `m${id}`, name, detail, icon: id as IconName, group: g.id, does: { open: id }, words: `${words} ${MORE[id] ?? ''}` })
  const [first, ...others] = p.tabs ?? []
  const own = one(p.id, p.name, g.title, first?.name ?? '')
  return [own, ...others.map((t) => one(t.id, t.name, p.name, ''))]
}))
const inside = (target: string, name: string, words = ''): Action => ({ id: `mcraft${target}`, name, detail: 'Prix & craft', icon: 'craft', group: 'kamas', does: { open: 'craft', target }, words })
places.push(inside('shopping', 'Courses', 'liste'), inside('ranking', 'Classement', 'suivis favoris'), { ...inside('review', 'Prix à revoir'), short: 'Prix' })

places.push({ ...inside('batch', 'Fournée du jour', 'fabriquer crafter'), detail: 'Bons plans', icon: 'ideas', does: { open: 'ideas', target: 'batch' } })
const drawer = (name: string, icon: IconName, to: string, words = ''): Action => ({ id: `d${to}`, name, detail: to === 'settings' || to === 'todo' ? 'ModuloFus' : 'Réglages', icon, group: 'outils', does: { drawer: to }, words })
places.push(
  drawer('Que faire maintenant', 'todo', 'todo', 'conseils idees'), drawer('Réglages', 'sliders', 'settings', 'options parametres raccourcis theme'),
  drawer('Écoute réseau', 'network', 'settings network', 'npcap'), drawer('Lecture automatique', 'screen', 'settings screen', 'ecran'), drawer('Prix partagés', 'share', 'settings share', 'partage'),
  drawer('Mises à jour', 'update', 'settings update', 'version'), drawer('Diagnostic', 'help', 'settings help', 'aide souci probleme panne bug marche'),
)

const tours = (running: boolean): Action[] => running
  ? [{ id: 'skip', name: 'Passer au suivant', short: 'Passer', detail: 'Tournée', icon: 'skip', group: 'kamas', does: { round: 'skip' }, words: 'tournee courses ventes' },
    { id: 'stop', name: 'Arrêter la tournée', short: 'Arrêter', detail: 'Tournée', icon: 'stop', group: 'kamas', does: { round: 'stop' }, words: 'courses ventes' }]
  : [{ id: 'buy', name: 'Faire les courses', short: 'Courses', detail: 'Le nom à chercher est copié', icon: 'deals', group: 'kamas', does: { round: 'buy' }, words: 'acheter achats tournee' },
    { id: 'sell', name: 'Faire les ventes', short: 'Vendre', detail: 'Le nom à chercher est copié', icon: 'sell', group: 'kamas', does: { round: 'sell' }, words: 'vendre tournee' },
    { id: 'check', name: 'Revoir les prix', short: 'Prix', detail: 'Le nom à chercher est copié', icon: 'review', group: 'kamas', does: { round: 'check' }, words: 'verifier anciens hdv tournee' }]
const people = (app: AppState): Action[] => app.accounts.flatMap((a) => (a.name
  ? [{ id: `a${a.id}`, name: a.name, detail: 'Personnage', icon: 'windows' as const, group: 'outils', does: { activate: a.id }, words: '' }] : []))

/** Sans rien taper : ce qui se lance d'un clic. */
export const quick = (app: AppState, round: Round | null): Action[] => [
  ...tours(!!round),
  { id: 'type', name: 'Lancer un minuteur', short: 'Minuteur', detail: '', icon: 'timers', group: 'outils', does: { type: 'minuteur ' }, words: '' },
  ...people(app).slice(0, 8),
]
const MOST = 3
/** Actions qui répondent à la recherche, avec leur rang : 0 et 1 passent devant les objets, le reste après. */
export function actions(query: string, app: AppState, round: Round | null): (Action & { rank: number })[] {
  const words = fold(query).split(' ').filter(Boolean)
  if (!words.length) return []
  const asked = readTimer(query)
  if (asked) return [{ ...timer(asked.text, asked.seconds), rank: 0 }]
  if (words.length === 1 && clock(words[0])) return [600, 1800, 3600].map((s) => ({ ...timer('Minuteur', s), rank: CLOCKS.includes(words[0]) ? 1 : 1.5 }))
  const start = words.join(' ')
  return [...tours(!!round), ...people(app), ...places].flatMap((a) => {
    const name = fold(a.name)
    const known = `${name} ${fold(a.words)}`.split(' ')
    if (!words.every((w) => known.some((k) => k.startsWith(w)))) return []
    // Deux ou trois lettres : l'objet cherché d'abord, sauf un personnage.
    const sure = start.length > 3 || (start.length > 1 && 'activate' in a.does)
    // Lancer se fait en l'écrivant : un début de mot cherche peut-être un objet.
    const said = !('round' in a.does) || words.every((w) => known.includes(w))
    // Un onglet passe devant la tournée du même nom : ouvrir ne lance rien. Trouvé par un autre mot que son nom : après les objets qui, eux, le portent.
    return [{ ...a, rank: name === start ? 0 : fold(a.short ?? '') === start ? ('round' in a.does ? 1 : 0) : !sure ? 2 : said && name.split(' ').some((n) => n.startsWith(words[0])) ? 1 : 1.5 }]
  }).sort((a, b) => a.rank - b.rank).slice(0, MOST)
}
