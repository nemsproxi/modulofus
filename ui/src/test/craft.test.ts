import { render, screen, within } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import CraftModule from '../lib/CraftModule.svelte'
import JobsModule from '../lib/JobsModule.svelte'
import { ago, lots, parsePrice } from '../lib/format'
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
  expect(plain(screen.getByTestId('decision'))).toContain("Crafter 17 540 d'économie")
  expect(plain(screen.getByTestId('total'))).toContain('23 960')
  expect(plain(document.body)).toContain('Revente : +16 710 kamas après taxe')
  expect(screen.getByText('à crafter')).toBeInTheDocument()
  expect(screen.getByText(/Au moins un prix date de plus de 24 h/)).toBeInTheDocument()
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
  const field = screen.getByLabelText('À crafter')
  await user.clear(field)
  await user.type(field, '7{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_set_basket', { id: ring, quantity: 7 })
})
test('le classement ouvre la fiche', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Classement' }))
  const rows = await screen.findAllByRole('listitem')
  expect(plain(rows[0])).toContain('Anneau Ouroboulos')
  expect(plain(rows[0])).toContain('+16 710')
  expect(plain(rows[1])).toContain('incomplet')
  await user.click(within(rows[0]).getByRole('button', { name: /Anneau Ouroboulos/ }))
  expect(await screen.findByRole('heading', { name: 'Anneau Ouroboulos' })).toBeInTheDocument()
})
test('courses : achats, lots, stock et sous-crafts', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  expect(plain(await screen.findByTestId('shopping-total'))).toMatch(/\d kamas/)
  const text = plain(document.body)
  expect(text).toContain("17 × Écailles d'Ouroboulos")
  expect(text).toMatch(/À fabriquer.*4 × Substrat de Fascine.*2 × Anneau Ouroboulos/)
  const field = screen.getByLabelText("Possédé : Écailles d'Ouroboulos")
  expect(field).toHaveValue('5')
  await user.clear(field)
  await user.type(field, '9{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_set_stock', { id: demo.resource.item.id, quantity: 9 })
})
test('réglages de calcul', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Calcul' }))
  const tax = await screen.findByLabelText('Taxe de vente (%)')
  expect(tax).toHaveValue('2')
  await user.clear(tax)
  await user.type(tax, '1,5{Enter}')
  expect(invoke).toHaveBeenCalledWith('craft_set_prefs', { prefs: { ...demo.craft_prefs, tax: 150 } })
  await user.click(screen.getByRole('switch', { name: 'Seulement mes métiers' }))
  expect(invoke).toHaveBeenCalledWith('craft_set_prefs', { prefs: expect.objectContaining({ onlyMyJobs: true }) })
})

test('plan de métier', async () => {
  render(JobsModule, { state: sample() })
  expect(plain(await screen.findByTestId('job-total'))).toContain('119 700')
  const text = plain(document.body)
  expect(text).toContain('80 à 84 : 5 × Anneau Ouroboulos')
  expect(text).toContain('XP estimée')
  expect(text).toContain('365 recettes écartées, il manque des prix')
  await user.selectOptions(screen.getByLabelText('Métier'), 'Alchimiste')
  expect(invoke).toHaveBeenCalledWith('craft_set_prefs', { prefs: { ...demo.craft_prefs, job: { ...demo.craft_prefs.job, job: 26 } } })
})
test('objectif hors d’atteinte : le plan le dit', async () => {
  replies.job_plan = { ...demo.job_plan, reached: 82, goal: { ...demo.job_plan.goal, to: 100 } }
  render(JobsModule, { state: sample() })
  expect(await screen.findByText('Le plan s’arrête au niveau 82 : plus assez de recettes avec un prix connu.')).toBeInTheDocument()
})
test('saisir un prix manquant depuis le plan de métier', async () => {
  render(JobsModule, { state: sample() })
  const first = demo.job_plan.toCheck[0].item
  await user.click(await screen.findByRole('button', { name: `Prix de ${first.name}` }))
  replies.craft_sheet = demo.resource
  expect(await screen.findByLabelText(/Lot de 1$|Offre la moins chère/)).toBeInTheDocument()
})
test('les ingrédients à consulter se copient', async () => {
  render(JobsModule, { state: sample() })
  const first = demo.job_plan.toCheck[0].item.name
  await user.click(await screen.findByRole('button', { name: `Copier ${first}` }))
  expect(writeText).toHaveBeenCalledWith(first)
})
