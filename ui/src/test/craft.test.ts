import { cleanup, render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import CraftModule from '../lib/CraftModule.svelte'
import JobsModule from '../lib/JobsModule.svelte'
import { ago, lots, parsePrice } from '../lib/format'
import type { Shopping } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
let replies: Record<string, unknown>
const invoke = vi.spyOn(backend, 'invoke')
const writeText = vi.fn(async () => {})
beforeEach(() => {
  replies = structuredClone(demo) as Record<string, unknown>
  invoke.mockReset()
  invoke.mockImplementation((async (command: string, args?: { id?: number }) =>
    command === 'craft_sheet' && args?.id === demo.resource.item.id ? demo.resource : replies[command]) as never)
  writeText.mockClear()
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
})
const ring = demo.craft_sheet.item.id
const ranked = () => screen.findAllByRole('button', { name: /^(Anneau Ouroboulos|Gelano)/ })
/** Espaces fines et insécables ramenées à une espace. */
const plain = (e: HTMLElement) => e.textContent!.replace(/\s+/g, ' ')

async function openRing() {
  render(CraftModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'anneau')
  await user.click(await screen.findByRole('button', { name: /^Anneau Ouroboulos/ }))
  return screen.findByRole('heading', { name: 'Anneau Ouroboulos' })
}

test('les prix se tapent comme on les dit', () => {
  const cases: [string, number | null | undefined][] = [
    ['1200', 1200], ['1 200', 1200], ['1.200', 1200], ['1,5m', 1_500_000], ['12k', 12_000], ['2.5 M', 2_500_000],
    ['', null], ['abc', undefined], ['-5', undefined], ['0', undefined], ['1,5', undefined],
  ]
  for (const [text, value] of cases) expect(parsePrice(text), text).toBe(value)
})
test('âges et lots lisibles', () => {
  const now = demo.now
  expect([ago(now - 20, now), ago(now - 300, now), ago(now - 7200, now), ago(now - 3 * 86400, now)])
    .toEqual(["à l'instant", 'il y a 5 min', 'il y a 2 h', 'il y a 3 j'])
  expect(lots([[100, 1], [10, 2], [1, 3]])).toBe('1 × 100, 2 × 10, 3 × 1')
})

test('la fiche montre coût, décision et revente', async () => {
  await openRing()
  expect(plain(screen.getByTestId('decision'))).toMatch(/Crafter, 17 540 d'économie/)
  expect(plain(screen.getByTestId('total'))).toContain('23 960')
  expect(plain(document.body)).toMatch(/Brise ?\+28 280 ?Vends ?\+16 710 ?\(\+70 %\)/)
  expect(screen.getByText('à crafter')).toBeInTheDocument()
  expect(screen.getByTitle(/Au moins un prix date de plus de 24 h/)).toHaveTextContent('prix anciens')
})
test('la fiche dit ce que valent tes jets', async () => {
  replies.gear_worth = [{ price: 51_999, sure: true, better: 2, worse: 2, at: Date.now() / 1000 - 7300 }]
  await openRing()
  expect(await screen.findByText(/^51.999, vu il y a 2 h$/)).toBeInTheDocument()
  cleanup()
  replies.gear_worth = []
  await openRing()
  expect(screen.queryByText('Jets égaux'), "il n'en a pas").toBeNull()
})
test('la fiche dit si ça part, ou qu’on ne le sait pas', async () => {
  const cases: [unknown, string][] = [
    [demo.craft_demand, 'Part vite par 100 : 3 vendus, la moitié en moins de 7 h'],
    [{ ...demo.craft_demand, half: 12 * 86400, verdict: 'slow' }, 'Se vend lentement par 100 : 3 vendus, la moitié en moins de 12 jours'],
    [{ ...demo.craft_demand, lot: 1, sold: 2, half: null, verdict: 'unsure' }, '2 vendus en 3 mois : trop peu pour dire si ça part vite'],
    [{ ...demo.craft_demand, lot: 1, half: null, verdict: 'unsure' }, '3 vendus en 3 mois : délai inconnu'],
    [null, 'Pas vendu par toi depuis 3 mois : impossible de dire si ça part vite'],
  ]
  for (const [demand, text] of cases) {
    replies.craft_demand = demand
    await openRing()
    expect(await screen.findByText(text)).toBeInTheDocument()
    cleanup()
  }
})
test("cliquer sur un nom le copie", async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Copier Écailles d'Ouroboulos" }))
  expect(writeText).toHaveBeenCalledWith("Écailles d'Ouroboulos")
  expect(await screen.findByText("Copié : Écailles d'Ouroboulos")).toBeInTheDocument()
})
test('saisir le prix d’un ingrédient', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  const field = await screen.findByLabelText('Lot de 10')
  await user.type(field, '7,9k{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_set_price', { id: demo.resource.item.id, lot: 10, price: 7900 })
})
test('un prix illisible est refusé sans rien enregistrer', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  await user.type(await screen.findByLabelText('Lot de 10'), 'abc{Enter}')
  expect(await screen.findByText('Prix illisible. Exemples : 1200, 12k, 1,5m')).toBeInTheDocument()
  expect(invoke).not.toHaveBeenCalledWith('craft_set_price', expect.anything())
})
test('Entrée puis Tab : un seul relevé', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  await user.type(await screen.findByLabelText('Lot de 10'), '7900{Enter}')
  await user.tab()
  expect(invoke.mock.calls.filter(([c]) => c === 'craft_set_price')).toHaveLength(1)
})
test('confirmer un prix qui n’a pas bougé', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  await user.click(await screen.findByRole('button', { name: 'Toujours ce prix : Lot de 1' }))
  expect(invoke).toHaveBeenCalledWith('craft_set_price', { id: demo.resource.item.id, lot: 1, price: 820 })
})
test('passer au jeu au milieu d’une saisie n’enregistre rien', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  const field = await screen.findByLabelText('Lot de 10')
  await user.type(field, '79')
  // La fenêtre perd le focus, mais le champ reste l'élément actif de la page.
  field.dispatchEvent(new FocusEvent('blur'))
  expect(invoke).not.toHaveBeenCalledWith('craft_set_price', expect.anything())
  expect(field).toHaveValue('79')
})
test('les prix douteux, les surplus et les sous-crafts non comparés se voient', async () => {
  const s = structuredClone(demo.craft_sheet)
  Object.assign(s.craft, { suspicious: true, estimated: true })
  Object.assign(s.ingredients[0].cost, { suspicious: true, surplus: 89 })
  Object.assign(s.ingredients[4].cost, { craft: false, uncompared: true })
  replies.craft_sheet = s
  await openRing()
  expect(screen.getByTitle('Un prix utilisé est très différent des précédents : vérifie-le')).toHaveTextContent('prix à vérifier')
  expect(screen.getByTitle(/à vérifier/)).toBeInTheDocument()
  // Le reste avec le prix, une fois ouvert.
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  expect(plain(document.body)).toContain('89 en trop')
  await user.click(screen.getByRole('button', { name: 'Prix de Substrat de Fascine' }))
  expect(plain(document.body)).toContain('craft non comparé, il manque des prix')
})
test('le classement signale les prix estimés ou douteux', async () => {
  const [a, b] = structuredClone(demo.craft_ranking)
  Object.assign(a, { priceEstimated: true, priceSuspicious: true })
  replies.craft_ranking = [a, b]
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Classement' }))
  const [row] = await ranked()
  expect(plain(row)).toContain('à vérifier')
  expect(plain(row)).toContain('≈ +16 710')
})
test('le classement se trie aussi en pourcentage', async () => {
  const [a, b] = structuredClone(demo.craft_ranking)
  Object.assign(b, { profit: 100, margin: 90_000 })
  replies.craft_ranking = [a, b]
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Classement' }))
  await user.click(await screen.findByRole('radio', { name: 'En %' }))
  const rows = await ranked()
  expect(plain(rows[0])).toContain('Gelano')
  expect(plain(rows[0])).toContain('+900 %')
})
test('le stock caché se voit et se corrige', async () => {
  replies.craft_shopping = { ...demo.craft_shopping, inStock: [{ item: demo.resource.item, quantity: 200, feasible: true }], buy: [] }
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  const field = await screen.findByLabelText("Possédé : Écailles d'Ouroboulos")
  expect(field).toHaveValue('200')
  await user.click(screen.getByRole('button', { name: 'Vider le stock' }))
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: 'clearStock' })
  expect(screen.getByText(/^Stock vidé/)).toHaveTextContent('Stock vidé Annuler')
  await user.click(screen.getByRole('button', { name: 'Annuler' }))
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { restoreStock: demo.craft_shopping.stock } })
})
test('liste vidée par erreur : rendue d’un clic, loin du bouton du stock', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  const empty = await screen.findByRole('button', { name: 'Vider la liste' })
  expect(empty.closest('details'), 'rangé avec les objectifs').toHaveTextContent(/^Objectif/)
  expect(screen.getByRole('button', { name: 'Vider le stock' }).closest('details')).toBeNull()
  await user.click(empty)
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: 'clearBasket' })
  await user.click(screen.getByRole('button', { name: 'Annuler' }))
  const wanted = Object.fromEntries(demo.craft_shopping.basket.map((b) => [b.item.id, b.quantity]))
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { restoreBasket: wanted } })
  expect(screen.queryByText('Liste vidée')).toBeNull()
})
test('quitter un champ sans le changer n’enregistre rien', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  await user.click(await screen.findByLabelText('Lot de 1'))
  await user.tab()
  expect(invoke).not.toHaveBeenCalledWith('craft_set_price', expect.anything())
})
test("un équipement n'a pas de lots", async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: 'Prix de Anneau Ouroboulos' }))
  expect(await screen.findByLabelText('Offre la moins chère')).toBeInTheDocument()
  expect(screen.queryByLabelText('Lot de 10')).toBeNull()
})
test('prix manquants : pas de décision', async () => {
  replies.craft_sheet = demo.incomplete
  render(CraftModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'gelano')
  await user.click(await screen.findByRole('button', { name: /^Anneau Ouroboulos/ }))
  expect(plain(await screen.findByTestId('decision'))).toContain('Il manque 8 prix')
  expect(screen.queryByText(/économie/)).toBeNull()
})
test('suivre et ajouter aux courses', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: 'Suivre' }))
  expect(invoke).toHaveBeenCalledWith('craft_follow', { id: ring, on: false })
  const field = screen.getByLabelText('Aux courses')
  await user.clear(field)
  await user.type(field, '7{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_set_basket', { id: ring, quantity: 7 })
})
test('un objet suivi : le prix sous lequel être prévenu', async () => {
  replies.craft_sheet = { ...demo.craft_sheet, followed: true, alert: null, alertAuto: 31_125 }
  await openRing()
  const field = screen.getByLabelText<HTMLInputElement>("Me prévenir sous, à l'unité")
  expect(screen.getByTitle(/un quart sous son prix habituel/)).toHaveTextContent('Me prévenir sous')
  expect(field.placeholder.replace(/\s/g, ' ')).toBe('31 125')
  await user.type(field, '30k{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { alert: { item: ring, price: 30_000 } } })
  await user.clear(field)
  await user.type(field, 'abc{Enter}')
  expect(invoke.mock.calls.filter(([c]) => c === 'craft_change')).toHaveLength(1)
})
test('le classement ouvre la fiche', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Classement' }))
  const rows = await ranked()
  expect(plain(rows[0])).toContain('Anneau Ouroboulos')
  expect(plain(rows[0])).toContain('+16 710')
  expect(plain(rows[1])).toContain('prix manquants')
  await user.click(rows[0])
  expect(await screen.findByRole('heading', { name: 'Anneau Ouroboulos' })).toBeInTheDocument()
})
test('courses : achats, lots, stock et sous-crafts', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  expect(plain(await screen.findByTestId('shopping-total'))).toMatch(/\d kamas/)
  // Ce qui s'achète est sous les yeux, le reste se résume sur sa ligne.
  const parts = [...document.querySelectorAll('details')].map((d) => [plain(d.querySelector('summary')!).trim(), d.open])
  expect(parts).toEqual([['Objectif Anneau Ouroboulos ×2', false], ['Manquants 6Possédé', true], ['À rassembler Kiwi-Bleu, Prune', false], ['À fabriquer 2', false]])
  const text = plain(document.body)
  expect(text).toContain("17 × Écailles d'Ouroboulos")
  expect(text).toMatch(/À fabriquer.*4 × Substrat de Fascine.*2 × Anneau Ouroboulos/)
  const field = screen.getByLabelText("Possédé : Écailles d'Ouroboulos")
  expect(field).toHaveValue('5')
  await user.clear(field)
  await user.type(field, '9{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_set_stock', { id: demo.resource.item.id, quantity: 9 })
})
test('« J’ai tout acheté » remplit ce que tu possèdes, et se défait', async () => {
  const lines = demo.craft_shopping.buy.map((l) => ({ id: l.item.id, n: l.quantity }))
  const stock: Record<string, number> = { ...demo.craft_shopping.stock }
  const base = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a: { id: number; quantity: number }) => {
    if (c === 'craft_set_stock') { stock[a.id] = a.quantity; return }
    if (c === 'craft_shopping') return { ...demo.craft_shopping, stock: { ...stock }, buy: Object.keys(stock).length > 1 && lines.every((l) => stock[l.id] > 0) ? [] : demo.craft_shopping.buy }
    return base(c as never, a as never)
  }) as never)
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByRole('button', { name: "J'ai tout acheté" }))
  const scales = demo.resource.item.id
  // 5 déjà là, 17 à acheter.
  expect(invoke).toHaveBeenCalledWith('craft_set_stock', { id: scales, quantity: 22 })
  expect(await screen.findByText('Tu as tout')).toBeInTheDocument()
  expect(screen.getByText('À fabriquer').closest('details'), 'la suite').toHaveAttribute('open')
  expect(screen.getByText('À rassembler').closest('details'), 'et chez qui prendre le reste').toHaveAttribute('open')
  expect(await screen.findByRole('button', { name: /^Kiwi-Bleu/ }), 'le premier passage se lit sans clic').toHaveAttribute('aria-expanded', 'true')
  expect(invoke.mock.calls.filter(([c]) => c === 'craft_set_stock')).toHaveLength(lines.length)
  await user.click(screen.getByRole('button', { name: 'Annuler' }))
  expect(await screen.findByRole('button', { name: "J'ai tout acheté" })).toBeInTheDocument()
  expect(stock[scales]).toBe(5)
  expect(lines.filter((l) => l.id !== scales).every((l) => stock[l.id] === 0)).toBe(true)
})
test('tout est fabriqué : la liste se termine d’un clic, mène aux ventes, et se défait', async () => {
  const state = sample()
  state.settings.panels.network.enabled = true
  const { basket, craft } = demo.craft_shopping
  let view: Partial<Shopping> = { basket, craft, made: [], seen: false } as never
  let refusal: string | null = 'Rien à vendre dans les sacs de tes personnages.'
  const base = invoke.getMockImplementation()!
  const change = (c: unknown) => {
    if (c === 'made') view = { basket: [], craft: [], made: basket, seen: false } as never
    if (c === 'unmake') view = { basket, craft, made: [], seen: false } as never
    if (c === 'forget') view = { ...view, made: [], seen: false }
    if (c === 'clearBasket') view = { basket: [], craft: [], made: [], seen: false }
  }
  invoke.mockImplementation((async (c: string, a: { change: unknown }) => {
    if (c === 'round_sell' && refusal) throw refusal
    if (c === 'craft_change') return change(a.change)
    if (c === 'craft_shopping') return { ...demo.craft_shopping, buy: [], total: 0, ...view }
    return base(c as never, a as never)
  }) as never)
  const { unmount } = render(CraftModule, { state })
  const done = () => screen.findByRole('button', { name: "J'ai tout fabriqué" })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await done())
  expect(await screen.findByText('Liste de courses vide')).toBeInTheDocument()
  expect(invoke, 'le moteur retire aussi ce qui a servi').toHaveBeenCalledWith('craft_change', { change: 'made' })
  await user.click(screen.getByRole('button', { name: 'Annuler' }))
  await user.click(await done())
  const sell = await screen.findByRole('button', { name: 'Tout est fabriqué Faire les ventes' })
  await user.click(sell)
  expect(await screen.findByRole('alert')).toHaveTextContent("Ouvre l'HDV d'abord")
  refusal = null
  await user.click(sell)
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'stock', target: '' }))
  await vi.waitFor(() => expect(screen.queryByRole('button', { name: /^Tout est fabriqué/ }), 'servie').toBeNull())
  expect(screen.queryByRole('button', { name: 'Annuler' })).toBeNull()
  unmount()
  // Vidée sans rien fabriquer.
  change('unmake')
  render(CraftModule, { state })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByText('Objectif'))
  await user.click(screen.getByRole('button', { name: 'Vider la liste' }))
  expect(await screen.findByText('Liste de courses vide')).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: /^Tout est fabriqué/ })).toBeNull()
})
test('vu fabriqué dans le jeu : c’est dit en une ligne, et se défait', async () => {
  const base = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a: never) => (c === 'craft_shopping' ? { ...demo.craft_shopping, made: demo.craft_shopping.basket, seen: true } : base(c as never, a))) as never)
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  expect(plain(await screen.findByText(/^Fabriqué/))).toBe('Fabriqué : Anneau Ouroboulos ×2')
  await user.click(screen.getByRole('button', { name: 'Annuler' }))
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: 'unmake' })
})
test('le prix à 1 kama de moins se lit avant de le copier', async () => {
  await openRing()
  await user.click(screen.getByRole('button', { name: "Prix de Écailles d'Ouroboulos" }))
  const link = await screen.findByRole('button', { name: 'Copier 1 kama de moins : Lot de 1' })
  expect(link).toHaveTextContent('Copier 819')
  await user.click(link)
  expect(writeText).toHaveBeenCalledWith('819')
})
test('réglages de calcul', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Calcul' }))
  const tax = await screen.findByLabelText('Taxe de vente (%)')
  expect(tax).toHaveValue('2')
  await user.clear(tax)
  await user.type(tax, '1,5{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { tax: 150 } })
  await user.click(screen.getByRole('switch', { name: 'Seulement mes métiers' }))
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { onlyMyJobs: true } })
})

test('courses : chez qui prendre ce qu’on a déjà', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByRole('button', { name: /^Prune En banque 1 objet$/ }))
  await user.click(screen.getAllByRole('button', { name: "Copier Écailles d'Ouroboulos" }).at(-1)!)
  expect(writeText).toHaveBeenCalledWith("Écailles d'Ouroboulos")
  cleanup()
  replies.craft_gather = []
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await screen.findByText('À fabriquer')
  expect(screen.queryByText('À rassembler'), 'tout est dans un sac, ou stock inconnu').toBeNull()
})
test('plan de métier', async () => {
  render(JobsModule, { state: sample() })
  expect(plain(await screen.findByTestId('job-total'))).toContain('119 700')
  const text = plain(document.body)
  expect(text).toMatch(/5 × Anneau Ouroboulos ?80 à 84/)
  expect(text).toContain('XP estimée')
  expect(text).toContain(`Prix manquants ${demo.job_plan.incomplete} recettes`)
  await user.selectOptions(screen.getByLabelText('Métier'), 'Alchimiste')
  expect(invoke).toHaveBeenCalledWith('craft_change', { change: { goal: { job: 26 } } })
})
test('le bonus de l’Almanax se dit tout seul', async () => {
  const cases: [object | null, string][] = [
    [{ kind: 'xp', percent: 50, day: '2027-02-02', ahead: 0 }, "Aujourd'hui : +50 % d'XP"],
    [{ kind: 'saves', percent: 15, day: '2027-02-02', ahead: 1 }, "Demain : −15 % d'ingrédients"],
    [{ kind: 'more', percent: 25, day: '2027-02-02', ahead: 5 }, "Mardi 2 février : +25 % d'objets"],
  ]
  for (const [perk, text] of cases) {
    replies.job_plan = { ...demo.job_plan, perk }
    render(JobsModule, { state: sample() })
    expect(await screen.findByText(text)).toBeInTheDocument()
    cleanup()
  }
  replies.job_plan = { ...demo.job_plan, perk: null }
  render(JobsModule, { state: sample() })
  await screen.findByTestId('job-total')
  expect(screen.queryByTitle('Almanax')).toBeNull()
})
test('objectif hors d’atteinte : le plan le dit', async () => {
  replies.job_plan = { ...demo.job_plan, reached: 82, goal: { ...demo.job_plan.goal, to: 100 } }
  render(JobsModule, { state: sample() })
  expect(await screen.findByText('Arrêt au niveau 82 : prix manquants')).toBeInTheDocument()
})
test('la revente estimée ou douteuse se voit dans le bilan', async () => {
  replies.job_plan = { ...demo.job_plan, resaleEstimated: true, suspicious: true }
  render(JobsModule, { state: sample() })
  await screen.findByTestId('job-total')
  expect(plain(document.body)).toContain('≈ +83 650 kamas')
  expect(screen.getByTitle(/^Un prix utilisé est très différent des précédents/)).toBeInTheDocument()
})
test('ajouter aux courses, puis changer d’objectif', async () => {
  render(JobsModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Ajouter aux courses' }))
  expect(invoke).toHaveBeenCalledWith('job_to_basket', { today: expect.stringMatching(/^\d{4}-\d\d-\d\d$/) })
  expect(screen.getByRole('button', { name: 'Ajouté aux courses' })).toBeDisabled()
  replies.job_plan = { ...demo.job_plan, steps: [{ ...demo.job_plan.steps[0], count: 9 }] }
  await user.selectOptions(screen.getByLabelText('Métier'), 'Alchimiste')
  expect(await screen.findByRole('button', { name: 'Ajouter aux courses' })).toBeEnabled()
})
test('l’éditeur reste ouvert quand l’objet quitte la liste', async () => {
  render(JobsModule, { state: sample() })
  const first = demo.job_plan.toCheck[0].item
  await user.click(await screen.findByRole('button', { name: `Prix de ${first.name}` }))
  const field = await screen.findByLabelText(/^(Lot de 1|Offre la moins chère)$/)
  replies.job_plan = { ...demo.job_plan, toCheck: demo.job_plan.toCheck.slice(1) }
  await user.clear(field)
  await user.type(field, '55{Enter}')
  await screen.findByText('Terminé')
  expect(screen.getByLabelText(/^(Lot de 1|Offre la moins chère)$/)).toBeInTheDocument()
})
test('saisir un prix manquant depuis le plan de métier', async () => {
  render(JobsModule, { state: sample() })
  const first = demo.job_plan.toCheck[0].item
  await user.click(await screen.findByRole('button', { name: `Prix de ${first.name}` }))
  replies.craft_sheet = demo.resource
  expect(await screen.findByLabelText(/^(Lot de 1|Offre la moins chère)$/)).toBeInTheDocument()
})
test('les ingrédients à consulter se copient', async () => {
  render(JobsModule, { state: sample() })
  const first = demo.job_plan.toCheck[0].item.name
  await user.click(await screen.findByRole('button', { name: `Copier ${first}` }))
  expect(writeText).toHaveBeenCalledWith(first)
})
