/** Mêmes formes que `crates/core/src/workshop.rs`. `ui/src/test/demo.json` en contient de vrais exemples. */
export interface Item { id: number; name: string; level: number; kind: string; icon: number; equipment: boolean; craftable: boolean }
/** `shared` : vue par un autre joueur. */
export interface Offer { lot: number; price: number; at: number; shared: boolean }
export interface Cost {
  total: number; craft: boolean; estimated: boolean; missing: number; old: boolean; oldest: number | null; lots: [number, number][]
  surplus: number; suspicious: boolean; uncompared: boolean; blocked: boolean
}
export type Force = 'buy' | 'craft'
export interface Line { item: Item; quantity: number; cost: Cost; /** Choix imposé par le joueur. */ forced: Force | null }
export interface Sheet {
  item: Item; craftable: boolean; job: string; feasible: boolean; ingredients: Line[]; craft: Cost
  price: Offer | null; priceEstimated: boolean; priceOld: boolean; priceSuspicious: boolean
  decision: 'craft' | 'buy' | 'incomplete' | 'noPrice'
  saving: number | null; profit: number | null; margin: number | null
  offers: Offer[]; average: Offer | null; toVerify: number[]; followed: boolean
  /** Prix à l'unité choisi pour être prévenu, et celui qui sert sinon. */
  alert: number | null; alertAuto: number | null; inBasket: number; makes: number
}
export interface Reading { item: number; lot: number; price: number | null; at: number }
export interface Count {
  item: Item; quantity: number; feasible: boolean
  /** Le joueur a choisi de l'acheter. `buyPrice` : acheter vaut mieux, ou le craft n'est pas chiffrable. */
  buying: boolean; buyPrice: number | null; saving: number | null
}
export interface Shopping {
  basket: Count[]; buy: Line[]; craft: Count[]; total: number; estimated: boolean; missing: number; old: boolean; suspicious: boolean
  stock: Record<string, number>; inStock: Count[]
  /** Autres objets en stock, non montrés. */
  moreStock: number
  /** Ce qui vient d'être fabriqué. `seen` : d'après le jeu, sans que le joueur le dise. */
  made: Count[]; seen: boolean
}
export interface JobGoal { job: number; from: number; to: number; resale: boolean; cap: number; bonus: number; pack: number }
export interface JobView {
  goal: JobGoal; steps: { item: Item; count: number; from: number; to: number }[]
  reached: number; cost: number; resale: number; resaleEstimated: boolean; suspicious: boolean; old: boolean; estimated: boolean; incomplete: number
  toCheck: { item: Item; recipes: number }[]
  /** Bonus de l'Almanax du jour, ou le prochain : XP comptée dans le plan, ingrédients économisés, objets en plus. */
  perk: { kind: 'xp' | 'saves' | 'more'; percent: number; day: string; ahead: number } | null
}
export type Change = { tax: number } | { oldAfter: number } | { onlyMyJobs: boolean } | { jobLevel: { job: number; level: number } }
  | { makes: { item: number; count: number } } | { goal: Partial<JobGoal> } | { force: { item: number; way: Force | null } } | { alert: { item: number; price: number | null } } | 'clearBasket' | 'clearStock' | /** Tout fabriqué, finalement non, et passé à la suite. */ 'made' | 'unmake' | 'forget' | { restoreBasket: Record<number, number> } | { restoreStock: Record<number, number> }
export interface Prefs {
  followed: number[]; basket: Record<string, number>; stock: Record<string, number>; yields: Record<string, number>
  tax: number; oldAfter: number; onlyMyJobs: boolean; jobLevels: Record<string, number>; server: string; job: JobGoal
}
export interface CraftRow {
  item: Item; job: string; cost: number; price: number; profit: number; margin: number; estimated: boolean; old: boolean; suspicious: boolean
}
export interface AllCrafts { rows: CraftRow[]; complete: number; incomplete: number }
export interface Review { item: Item; reason: 'missing' | 'suspicious' | 'average' | 'shared' | 'old'; uses: number; at: number | null }
/** Quoi fabriquer aujourd'hui pour le vendre par `lot`, et combien. `outlay` : à acheter pour tout faire. */
export interface Batch { picks: { item: Item; quantity: number; lot: number; profit: number; demand: Demand | null; /** Métier et niveau qu'il faut, s'ils ne sont pas connus. */ job: [string, number] | null }[]; outlay: number; profit: number; /** Pourquoi elle est vide. */ lack: 'kamas' | 'prices' | 'room' | 'profit' | null }
/** Où prendre des ingrédients déjà possédés. `bank` : banque ou havre-sac de ce personnage. */
export interface Stop { name: string; bank: boolean; items: { item: Item; quantity: number }[] }
/** Liste en train d'être collée. `gone` : objets retirés à la main. */
export interface Draft { open: boolean; text: string; gone: number[] }
export interface Pasted { found: Count[]; /** Combien le joueur en a déjà. */ owned: Record<string, number>; unknown: string[] }
export interface Trade {
  id: number; item: number; state: 'bought' | 'listed' | 'sold' | 'withdrawn'; quantity: number; price: number; fees: number
  changes: number; at: number; closedAt: number | null
  /** Vente déduite de la disparition du lot. */
  guessed?: boolean
}
/** Lots identiques. `guessed` : disparu de l'HDV, vendu ou repris par le joueur. */
export interface AwayLot { ids: number[]; item: number; quantity: number; price: number; sold: boolean; guessed: boolean }
/** Ce qui a quitté l'HDV pendant l'absence d'un personnage, pas encore lu. */
export interface Back { name: string; since: number; until: number; earned: number; sold: number; unsold: number; guessed: boolean; lots: AwayLot[] }
export interface AwayView { list: Back[]; names: Record<string, string> }
export interface TradesView {
  trades: Trade[]; names: Record<string, string>
  summary: { bought: number; sold: number; fees: number; balance: number; pending: number; items: { item: number; soldQuantity: number; balance: number }[] }
}
export interface Sale { item: number; quantity: number; price: number; /** Ligne du chat, pour reconnaître une vente déjà notée. */ line?: string }
export interface SalesView { sales: { found: Sale[]; known: boolean[]; unknown: string[] }; names: Record<string, string> }
export type TradeChange = { buy: Sale } | { list: Sale } | { sold: number } | { sales: Sale[] }
  | { reprice: { id: number; price: number; fee: number } } | { withdraw: number } | { notSold: number } | { remove: number }
/** Résumé montré au survol d'un objet dans Dofus. */
export interface Glance {
  id: number; name: string; craftable: boolean; craft: number | null; craftEstimated: boolean; missing: number
  market: number | null; marketAt: number | null; average: number | null; old: boolean
}
export interface ScreenStatus {
  error: string | null; trades: number
  recent: { id: number; name: string; average: number | null; offers: [number, number | null][]; market: boolean; at: number }[]
}
export interface NetStatus {
  phase: 'off' | 'missing' | 'listening' | 'failed'; error: string | null; traffic: boolean
  /** Dofus parle, mais ses messages ne sont plus reconnus. */
  lost: boolean
  kamas: Record<string, number>; stock: number; averages: number
  recent: { at: number; what: 'offers' | 'bought' | 'listed' | 'sold' | 'crushed'; name: string; quantity: number; price: number }[]
}
/** Coefficient de brisage, en pour cent, et quand il a été relevé. */
export interface Coef { value: number; at: number }
/** Comment partent les ventes du joueur, par lot de cette taille. `half` : secondes en moins desquelles la moitié est partie. */
export interface Demand { lot: number; sold: number; unsold: number; waiting: number; half: number | null; verdict: 'quick' | 'steady' | 'slow' | 'unsure' }
/** 1 kama sous l'annonce la moins chère aux jets au moins aussi bons. `price` : `null`, inconnu. `better`, `worse` : annonces au moins
 * aussi bonnes, et moins bonnes. `sure` : une deuxième demande à peu près autant. */
export interface Fair { price: number | null; sure: boolean; better: number; worse: number; at: number }
/** Que faire d'un objet possédé. `craft` : fabrication qui rapporte plus que le vendre. `places` : qui l'a. */
export interface StockRow {
  item: Item; quantity: number; outlet: 'sell' | 'crush'; value: number; lots: [number, number][]; estimated: boolean; old: boolean; careful: boolean
  craft: { id: number; name: string; profit: number; ready: number; demand: Demand | null } | null
  /** À briser : le coefficient compté. À vendre : un coefficient trop vieux pour conseiller de briser. */
  coef: Coef | null
  demand: Demand | null
  /** Équipement à vendre : ce que valent les jets de chaque exemplaire. */
  jets?: Fair[]
  places: { name: string; bank: boolean; count: number }[]
}
export interface Stash { rows: StockRow[]; more: number; total: number; unpriced: number }
/** Vente en cours à revoir. `rival` : autre vendeur moins cher. `above` : pour cent au-dessus du prix moyen. */
export interface ToReview {
  item: Item; lot: number; price: number; count: number; sellers: string[]; rival: Offer | null; slow: number | null; endsIn: number | null
  above: number | null; put: number | null; tooLow: boolean
}
/** `unseen` : objets en vente dont le prix n'a pas été revu depuis longtemps. */
export interface SalesReview { lines: ToReview[]; more: number; unseen: number }
export interface Hand { name: string; kamas: number; today: number; /** Vu pour la dernière fois. */ at: number }
/** Kamas de chaque personnage. `asleep` : pas vus depuis longtemps. `run` : session en cours, si ses kamas viennent du jeu. `sold` : ventes en HDV par session. */
export interface Purse {
  hands: Hand[]; asleep: Hand[]; days: { at: number; gain: number }[]; heard: string[]
  run: { before: number; after: number; gains: [string, number][] } | null; sold: Record<string, number>
}
/** Kamas, stock et ventes en cours de tous les personnages. `curve` : un point par jour relevé, le dernier à l'instant. `rough` : prix
 * anciens ou manquants. `gains` : depuis le dernier jour relevé, puis sur une semaine. */
/** Kamas sortis d'un sac sans raison connue. `n` désigne la réponse. */
export interface Ask { n: number; name: string; at: number; amount: number }
/** `vault` : kamas sans doute en banque. `asks` : en banque ou dépensés, hors du total. Le plus récent d'abord. */
export interface Fortune {
  total: number; kamas: number; stock: number; sale: number; vault: number; asks: Ask[]; rough: boolean
  curve: { at: number; total: number; rough: boolean }[]; gains: { days: number; amount: number; rough: boolean }[]
}
export interface Crushed {
  item: Item; coef: Coef | null
  /** `fresh` : moins d'un jour. `old` : moins d'une semaine, compté à 100 % au plus. `unknown` : jamais relevé, ou oublié. */
  trust: 'fresh' | 'old' | 'unknown'
  /** Coefficient utilisé : le dernier relevé s'il compte encore, ou 100 %. */
  used: number
  lines: { name: string; rune: string; quantity: number; focused: number; value: number | null }[]
  plain: number; focus: string | null; best: number; cost: number | null; profit: number | null; breakEven: number | null; missing: number
}
/** `elsewhere` : d'autres équipements, sur un autre serveur, ne sont pas comptés. */
export interface Owned { list: Crushed[]; elsewhere: boolean }
export interface Deal { item: Item; price: number; worth: number; gain: number; reason: 'jets' | 'runes'; coef: Coef | null; quality: number; jets: string[]; at: number }
/** Objet suivi vu à bon prix. `usual`, `goal` : prix habituel de ce lot, et prix choisi par le joueur. */
export interface Signal { item: Item; lot: number; price: number; at: number; shared: boolean; usual: number | null; goal: number | null; new: boolean }
export interface Watched { signals: Signal[]; followed: number }
/** Une chose à faire maintenant. `others` : autres objets sur la même ligne. `value` : kamas à encaisser, ou gagnés. `swing` : écart avec
 * le prix habituel, en pour cent. */
export interface Step { kind: 'back' | 'behind' | 'sell' | 'craft' | 'crush' | 'almanax' | 'buy'; item: Item; count: number; others: number; value: number | null; swing: number | null }
/** Prix qui a bougé. `up` : monté, à vendre ; sinon baissé, à stocker. `lot` : zéro pour un prix moyen à l'unité. `count` : possédés, ou
 * utilisés en un mois. */
export interface Move { item: Item; up: boolean; lot: number; price: number; usual: number; at: number; count: number; stake: number }
export interface Split { item: Item; buy: Offer; sell: Offer; gain: number }
export interface Deals { deals: Deal[]; splits: Split[]; watched: number }
export interface CrushRunes { fusions: { from: string; to: string; cost: number; value: number; gain: number }[]; unpriced: string[] }
export interface Idea {
  item: Item; job: string; outlet: 'sell' | 'crush'; cost: number; outlay: number; income: number; profit: number; margin: number
  ready: number; estimated: boolean; old: boolean; careful: boolean; coef: Coef | null; demand: Demand | null
}
export interface IdeaFilter { sort: 'profit' | 'margin' | 'selling'; ready: boolean; budget: number | null; real: boolean }

/** Étape d'une tournée. `price` : d'un seul lot. */
export interface Leg {
  item: Item; quantity: number; lots: { size: number; count: number; price: number | null }[]; total: number | null; estimated: boolean; old: boolean
}
/** Tournée en cours. Le nom de la première étape est dans le presse-papiers. */
export interface Round { kind: 'buy' | 'sell' | /** Prix à revoir : rien à acheter, `quantity` vaut zéro. */ 'check'; /** Personnage qui vend. */ who: string | null; legs: Leg[] }
/** Annonce d'une tournée près de la souris. Sans étape, elle est finie. */
/** `who` : personnage qui vend, dit au départ. */
/** `kind` : la tournée finie. `next` : ce que ses courses permettent de fabriquer. */
export interface Notice { leg: Leg | null; who?: string; kind?: Round['kind']; next?: Item | null }
/** Annonce demandée par la recherche flottante, une fois refermée. */
export interface Said { big: string; line: string }

/** Prix à mettre pour un lot. Une clé par cas, comme dans le moteur. */
export type Advice = { put: number } | { low: number } | { high: number } | { blind: number } | { unchecked: number } | { alone: number } | 'noOffer' | 'unread' | { tooLow: number }
/** Le même lot, déjà en vente : son retard sur le moins cher, et la taxe d'un changement de prix. */
export type Standing = 'best' | { behind: { mine: number; gap: number; fee: number; days: number; wait: boolean } }
export interface Copied { name: string; item: number; equipment?: boolean; unknown?: boolean; lot: number | null; lowest: number | null; advice: Advice | null; standing: Standing | null; demand: Demand | null; /** Seulement s'il est nettement au-dessus du prix copié. */ fair?: Fair | null; at: number }
