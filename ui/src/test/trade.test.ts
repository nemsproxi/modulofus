import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample, type AppState } from '../api'
import CraftModule from '../lib/CraftModule.svelte'
import JobsModule from '../lib/JobsModule.svelte'
import Launcher from '../lib/Launcher.svelte'
import Palette from '../lib/Palette.svelte'
import SearchModule from '../lib/SearchModule.svelte'
import Settings from '../lib/Settings.svelte'
import TradesModule from '../lib/TradesModule.svelte'
import TravelModule from '../lib/TravelModule.svelte'
import WindowsModule from '../lib/WindowsModule.svelte'
import { bestSale } from '../lib/sale'
import demo from './demo.json'

const user = userEvent.setup()
let replies: Record<string, unknown>
const invoke = vi.spyOn(backend, 'invoke')
const writeText = vi.fn(async () => {})
beforeEach(() => {
  replies = structuredClone(demo) as Record<string, unknown>
  invoke.mockReset()
  invoke.mockImplementation((async (command: string) => replies[command]) as never)
  writeText.mockClear()
  localStorage.clear()
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
})
const show = (component: any, change: (s: AppState) => void = () => {}) => {
  const state = sample()
  change(state)
  return render(component, { state })
}
const plain = (e: HTMLElement) => e.textContent!.replace(/\s+/g, ' ')
const ring = demo.craft_sheet.item.id

test('meilleure découpe pour vendre', () => {
  const offers = [{ lot: 1, price: 60 }, { lot: 10, price: 500 }, { lot: 100, price: 7000 }]
  // Dix lots de 10 valent moins que cent unités ou un lot de 100.
  expect(bestSale(235, offers)).toEqual({ lots: [[100, 2], [1, 35]], total: 16_100, left: 0 })
  expect(bestSale(35, [{ lot: 10, price: 500 }])).toEqual({ lots: [[10, 3]], total: 1500, left: 5 })
  expect(bestSale(5, [])).toEqual({ lots: [], total: 0, left: 5 })
  expect(bestSale(1000, [{ lot: 100, price: 7000 }, { lot: 1000, price: 60_000 }]).lots).toEqual([[100, 10]])
})

test('fenêtres : alertes, rangement et retour', async () => {
  show(WindowsModule, (s) => { s.accounts[1].alert = 1; s.canUndoArrange = true })
  expect(screen.getByTitle("Appelle, n° 1 dans la file")).toHaveTextContent('1')
  await user.click(screen.getByRole('button', { name: 'Mosaïque' }))
  expect(invoke).toHaveBeenCalledWith('arrange', { layout: 'grid' })
  await user.click(screen.getByRole('button', { name: 'Annuler' }))
  expect(invoke).toHaveBeenCalledWith('undo_arrange')
})
test('le jeu est plus récent que les données', async () => {
  show(Launcher, (s) => { s.newerGame = '3.9.1.2' })
  await user.click(screen.getByRole('button', { name: 'Mes modules' }))
  expect(screen.getByText(/Dofus est passé en 3.9.1.2/)).toBeInTheDocument()
})
test('nouveaux raccourcis et thème', async () => {
  show(Settings)
  for (const name of ['Premier personnage', 'Revenir au précédent affiché', "Fenêtre qui m'appelle", 'Recherche globale']) {
    expect(screen.getByRole('button', { name: `${name} : aucun` })).toBeInTheDocument()
  }
  expect([...document.querySelectorAll('h2')].map((h) => h.textContent), 'quatre parties : tout tient sans défiler').toEqual(['En arrière-plan', 'Raccourcis', 'Même clic partout', 'ModuloFus'])
  await user.click(screen.getByRole('button', { name: 'Diagnostic' }))
  expect(await screen.findByRole('status')).toHaveTextContent("Copié. Envoie-le à la personne qui t'a donné ModuloFus. Aucun nom de personnage dedans.")
  await user.selectOptions(screen.getByRole('combobox', { name: 'Thème' }), 'Brakmar')
  expect(invoke).toHaveBeenCalledWith('set_theme', { theme: 'brakmar' })
})

test('tous les crafts, filtrés par métier et niveau', async () => {
  show(CraftModule)
  await user.click(screen.getByRole('tab', { name: 'Classement' }))
  await user.click(await screen.findByRole('radio', { name: 'Tous' }))
  expect(await screen.findByRole('button', { name: /^Anneau Ouroboulos.*Coût 23.960, \+70/ })).toBeInTheDocument()
  expect(plain(document.body)).toMatch(/recettes sans tous les prix/)
  await user.selectOptions(screen.getByRole('combobox', { name: 'Métier' }), 'Bijoutier')
  expect(invoke).toHaveBeenLastCalledWith('craft_all', { filter: { job: 16, min: 1, max: 200 } })
})
test('prix à revoir', async () => {
  show(CraftModule)
  await user.click(screen.getByRole('tab', { name: 'Prix' }))
  const first = demo.craft_review[0].item.name
  expect(await screen.findByRole('button', { name: `Copier ${first}` })).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: `Prix de ${first}` }))
  expect(invoke).toHaveBeenCalledWith('craft_history', { id: demo.craft_review[0].item.id })
})
test('coller une liste dans les courses', async () => {
  show(CraftModule)
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByText('Objectif'))
  await user.click(await screen.findByRole('button', { name: 'Coller une liste' }))
  expect(screen.getByRole('textbox', { name: 'Liste à ajouter' }), 'prêt à coller').toHaveFocus()
  await user.type(screen.getByRole('textbox', { name: 'Liste à ajouter' }), '2x Gelano')
  expect(await screen.findByText('Pas reconnu : Potion inconnue')).toBeInTheDocument()
  expect(screen.getByText('tu en as 5'), 'déjà possédé').toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: "Retirer : Écailles d'Ouroboulos" }))
  await user.click(screen.getByRole('button', { name: 'Ajouter 1 objet' }))
  expect(invoke).toHaveBeenCalledWith('craft_add_basket', { items: [[demo.craft_read_list.found[0].item.id, 2]] })
})
test('liste collée : un double clic n’ajoute qu’une fois, et une ligne retirée ne revient pas', async () => {
  show(CraftModule)
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByText('Objectif'))
  await user.click(await screen.findByRole('button', { name: 'Coller une liste' }))
  const field = screen.getByRole('textbox', { name: 'Liste à ajouter' })
  await user.type(field, '2x Gelano')
  await user.click(await screen.findByRole('button', { name: "Retirer : Écailles d'Ouroboulos" }))
  await user.type(field, 's')
  await new Promise((r) => setTimeout(r, 20))
  expect(screen.queryByRole('button', { name: "Retirer : Écailles d'Ouroboulos" })).toBeNull()
  const answer = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a: never) => { await new Promise((r) => setTimeout(r, 30)); return answer(c, a) }) as never)
  await user.dblClick(screen.getByRole('button', { name: 'Ajouter 1 objet' }))
  await vi.waitFor(() => expect(screen.queryByRole('textbox', { name: 'Liste à ajouter' })).toBeNull())
  expect(invoke.mock.calls.filter(([c]) => c === 'craft_add_basket')).toHaveLength(1)
})
test('liste collée : le texte reste quand les courses se vident', async () => {
  show(CraftModule)
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByText('Objectif'))
  await user.click(await screen.findByRole('button', { name: 'Coller une liste' }))
  await user.type(screen.getByRole('textbox', { name: 'Liste à ajouter' }), '2x Gelano')
  const answer = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a: never) => c === 'craft_shopping' ? { ...demo.craft_shopping, basket: [], buy: [], craft: [] } : answer(c, a)) as never)
  await user.click(screen.getByRole('button', { name: 'Vider la liste' }))
  expect(await screen.findByText('Liste de courses vide')).toBeInTheDocument()
  expect(screen.getByRole('textbox', { name: 'Liste à ajouter' })).toHaveValue('2x Gelano')
})
test('forcer un ingrédient et copier le prix moins 1', async () => {
  show(CraftModule)
  await user.type(screen.getByRole('searchbox'), 'anneau')
  await user.click(await screen.findByRole('button', { name: /^Anneau Ouroboulos/ }))
  await user.click(await screen.findByRole('button', { name: 'Prix de Substrat de Fascine' }))
  const choice = await screen.findByRole('combobox', { name: 'Substrat de Fascine' })
  await user.selectOptions(choice, 'Acheter')
  const sub = demo.craft_sheet.ingredients.find((l) => l.item.name === 'Substrat de Fascine')!.item.id
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { force: { item: sub, way: 'buy' } } })
  await user.click(screen.getByRole('button', { name: 'Copier 1 kama de moins' }))
  expect(writeText).toHaveBeenCalledWith('41499')
  await user.click(screen.getByRole('button', { name: 'Fiche DofusDB' }))
  expect(invoke).toHaveBeenCalledWith('open_site', { url: `https://dofusdb.fr/fr/database/object/${ring}` })
})
test('métiers : bonus et pack', async () => {
  const plan = replies.job_plan as typeof demo.job_plan
  // Revente comprise, faire soi-même rapporte : un pack même bon marché ne vaut pas le coup.
  plan.goal.pack = 100_000
  show(JobsModule)
  const bonus = await screen.findByLabelText("Bonus d'XP (%)")
  await user.clear(bonus)
  await user.type(bonus, '50{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { goal: { bonus: 50 } } })
  expect(plain(document.body)).toContain("Faire soi-même : 183 650 kamas d'économie")
})

test('achats et ventes : bilan, vendu, nouveau prix', async () => {
  show(TradesModule)
  expect(plain(await screen.findByTestId('balance'))).toMatch(/Bilan ?\+14 470 kamas/)
  expect(plain(document.body)).toContain('Encore en vente900 000')
  await user.click(screen.getByRole('button', { name: 'Vendu : Gelano' }))
  expect(invoke).toHaveBeenCalledWith('trades_change', { change: { sold: 3 } })
  await user.click(screen.getByRole('button', { name: /^Gelano.*900/ }))
  await user.click(screen.getByRole('button', { name: 'Changer le prix : Gelano' }))
  await user.type(screen.getByLabelText('Nouveau prix'), '850k')
  await user.type(screen.getByLabelText('Frais payés'), '8500')
  await user.click(screen.getByRole('button', { name: 'Enregistrer' }))
  expect(invoke).toHaveBeenCalledWith('trades_change', { change: { reprice: { id: 3, price: 850_000, fee: 8500 } } })
})
test('beaucoup d’objets en vente : les derniers d’abord, le bilan reste à portée', async () => {
  const book = replies.trades_get as { trades: { id: number; at: number; state: string; quantity: number }[] }
  const one = book.trades.find((t) => t.state === 'listed')!
  book.trades = Array.from({ length: 8 }, (_, i) => ({ ...one, id: 100 + i, quantity: 1 + i, at: demo.now - 1000 + i }))
  show(TradesModule)
  expect(await screen.findAllByRole('button', { name: /^Vendu :/ })).toHaveLength(5)
  expect(plain(document.body)).toMatch(/En vente 8.*Gelano ?×8.*Gelano ?×7/)
  await user.click(screen.getByRole('button', { name: 'Voir plus' }))
  expect(screen.getAllByRole('button', { name: /^Vendu :/ })).toHaveLength(8)
})
test('une vente déduite peut être corrigée', async () => {
  const book = replies.trades_get as { trades: { id: number; state: string; guessed?: boolean }[] }
  const sold = book.trades.find((t) => t.state === 'sold')!
  sold.guessed = true
  show(TradesModule)
  await user.click(await screen.findByRole('button', { name: "Je l'avais repris : Anneau Ouroboulos" }))
  expect(invoke).toHaveBeenCalledWith('trades_change', { change: { notSold: sold.id } })
})
test('noter une mise en vente', async () => {
  show(TradesModule)
  await user.type(await screen.findByRole('searchbox', { name: 'Objet acheté ou vendu' }), 'anneau')
  await user.click(await screen.findByRole('button', { name: /^Anneau Ouroboulos/ }))
  await user.click(screen.getByRole('radio', { name: 'Je le mets en vente' }))
  await user.type(screen.getByLabelText('Prix total'), '41,4k')
  await user.click(screen.getByRole('button', { name: 'Noter' }))
  expect(invoke).toHaveBeenCalledWith('trades_change', { change: { list: { item: ring, quantity: 1, price: 41_400 } } })
})
test('ventes collées depuis le chat', async () => {
  show(TradesModule)
  await user.click(await screen.findByRole('button', { name: 'Coller le chat' }))
  await user.type(screen.getByRole('textbox', { name: 'Texte du chat' }), 'Banque')
  await user.click(screen.getByRole('button', { name: 'Lire' }))
  await user.click(await screen.findByRole('button', { name: 'Ajouter 1 vente' }))
  expect(invoke).toHaveBeenCalledWith('trades_change', { change: { sales: demo.trades_read.sales.found } })
})

test('une vente déjà notée est décochée, et un prix ancien signalé', async () => {
  const reply = replies.trades_read as typeof demo.trades_read
  reply.sales.found.push(reply.sales.found[0])
  reply.sales.known = [true, false]
  const sheet = replies.craft_sheet as typeof demo.craft_sheet
  sheet.offers[0].at = demo.now - 21 * 86_400
  show(TradesModule)
  await user.click(await screen.findByRole('button', { name: 'Coller le chat' }))
  await user.type(screen.getByRole('textbox', { name: 'Texte du chat' }), 'Banque')
  await user.click(screen.getByRole('button', { name: 'Lire' }))
  expect(await screen.findByText('déjà notée')).toBeInTheDocument()
  expect(screen.getByRole('button', { name: 'Ajouter 1 vente' })).toBeInTheDocument()
  await user.type(screen.getByRole('searchbox'), 'anneau')
  await user.click(await screen.findByRole('button', { name: /^Anneau Ouroboulos/ }))
  await user.click(screen.getByRole('radio', { name: 'Je le mets en vente' }))
  expect(await screen.findByText(/il y a 21 j, à revérifier avant de vendre/)).toBeInTheDocument()
})
test('un objectif moins cher à acheter', async () => {
  const goal = (replies.craft_shopping as typeof demo.craft_shopping).basket[0] as { buyPrice: number | null; saving: number | null }
  Object.assign(goal, { buyPrice: 40_000, saving: 7000 })
  show(CraftModule)
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByRole('button', { name: "L'acheter" }))
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { force: { item: ring, way: 'buy' } } })
})

test('recherche globale : un lieu se copie et rend la main au jeu', async () => {
  show(SearchModule)
  await user.type(screen.getByRole('searchbox'), 'casper kolateur')
  await user.keyboard('{Enter}')
  expect(writeText).toHaveBeenCalledWith('/travel -76,-46')
  expect(invoke).toHaveBeenCalledWith('back_to_game')
})
test('recherche globale : objet au clavier', async () => {
  show(SearchModule)
  await user.type(screen.getByRole('searchbox'), 'ouroboulos')
  const option = await screen.findByRole('option', { name: /^Anneau Ouroboulos.*niv. 80/ })
  await user.click(option)
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: String(ring) })
})
test('recherche globale : donjon et quête', async () => {
  show(SearchModule)
  await user.type(screen.getByRole('searchbox'), 'dragon cochon')
  await user.click(await screen.findByRole('option', { name: /^Antre du Dragon Cochon.*Donjon, niv. 100/ }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'dungeons', target: 'Antre du Dragon Cochon' })
})
test('recherche : image, prix, et où trouver l’objet', async () => {
  const before = invoke.getMockImplementation()!
  const blé = { id: 289, name: 'Blé', kind: 'Céréale', level: 1, craftable: false }
  invoke.mockImplementation((async (c: string, a: never) => (c === 'craft_search' ? [blé] : c === 'search_details' ? [{ id: 289, icon: 34_289, market: 12, average: 15, craft: null }] : before(c, a))) as never)
  const { container } = show(SearchModule)
  await user.type(screen.getByRole('searchbox'), 'blé')
  const option = await screen.findByRole('option', { name: /^Blé.*Céréale.*12/ })
  await vi.waitFor(() => expect(option.querySelector('img')?.src).toContain('/item/34289-64.png'))
  // Une seule ligne par objet, même s'il se récolte.
  expect(screen.getAllByRole('option', { name: /^Blé ?Céréale/ })).toHaveLength(1)
  expect(screen.getByRole('button', { name: 'Copier le trajet : Blé' })).toHaveAttribute('title', 'Copier le trajet et voir le circuit (Ctrl + Entrée)')
  await user.keyboard('{Control>}{Enter}{/Control}')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'harvest', target: 'Blé>' }))
  expect(writeText, 'le trajet est déjà copié').toHaveBeenLastCalledWith(expect.stringMatching(/^\/travel -?\d+,-?\d+$/))
  option.querySelector('img')?.dispatchEvent(new Event('error'))
  await vi.waitFor(() => expect(container.querySelector('img')).toBeNull())
})
test('recherche : pas de lieux hors sujet quand un objet correspond', async () => {
  const before = invoke.getMockImplementation()!
  let found = [{ id: 421, name: 'Ortie', kind: 'Plante', level: 1, craftable: false }]
  invoke.mockImplementation((async (c: string, a: never) => (c === 'craft_search' ? found : before(c, a))) as never)
  show(SearchModule)
  await user.type(screen.getByRole('searchbox'), 'ortie')
  await screen.findByRole('option', { name: /^Ortie ?Plante/ })
  expect(screen.queryByRole('option', { name: /^Sortie/ })).toBeNull()
  found = []
  await user.type(screen.getByRole('searchbox'), '{Backspace}')
  expect((await screen.findAllByRole('option', { name: /^Sortie/ })).length).toBeGreaterThan(0)
})
test('recherche flottante : Échap rend la main à la fenêtre d’avant, un trajet au jeu', async () => {
  show(Palette)
  await user.type(screen.getByRole('searchbox'), '{Escape}')
  expect(invoke).toHaveBeenCalledWith('close_palette', { to: 'before' })
  expect(invoke.mock.calls.filter(([c]) => c === 'close_palette')).toHaveLength(1)
  await user.type(screen.getByRole('searchbox'), 'casper kolateur{Enter}')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('close_palette', { to: 'game' }))
})
test('recherche : une quête s’ouvre dans la même fenêtre, qui reste là', async () => {
  show(SearchModule)
  await user.type(screen.getByRole('searchbox'), 'eternelle moisson')
  await user.click((await screen.findAllByRole('option', { name: /Quête, niv/ }))[0])
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'quests', target: expect.any(String) })
  expect(invoke).not.toHaveBeenCalledWith('hide_window')
})
test('recherche sans rien taper : ses lieux et favoris, et Entrée ne copie rien par erreur', async () => {
  const before = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a: never) => (c === 'desk_get' ? { places: [{ id: 1, name: 'Mon enclos', x: -16, y: 4 }], favorites: ['PNJ|Casper Kolateur|-76|-46|Monde des Douze', 'inconnu'] } : before(c, a))) as never)
  show(SearchModule)
  const [mine] = await screen.findAllByRole('option')
  expect(mine).toHaveTextContent('Mon enclos')
  writeText.mockClear()
  await user.type(screen.getByRole('searchbox'), '{Enter}')
  expect(writeText).not.toHaveBeenCalled()
  await user.type(screen.getByRole('searchbox'), '{ArrowDown}{Enter}')
  expect(writeText).toHaveBeenCalledWith('/travel -16,4')
})
