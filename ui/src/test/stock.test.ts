import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import StockModule from '../lib/StockModule.svelte'
import type { Stash, StockRow } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')
const row = (id: number, name: string, more: Partial<StockRow> = {}): StockRow => ({
  item: { id, name, level: 1, kind: '', icon: 1, equipment: false, craftable: false },
  quantity: 230, outlet: 'sell', value: 11_200, lots: [[100, 2], [10, 3]], estimated: false, old: false, careful: false, craft: null, coef: null, demand: null, places: [], ...more,
})
let stash: Stash
beforeEach(() => {
  localStorage.clear()
  stash = { rows: [], more: 0, total: 0, unpriced: 0 }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'stock_advice' ? stash : undefined)) as never)
})

test('quoi vendre, comment, et qui l’a', async () => {
  stash = { more: 0, total: 61_200, unpriced: 1, rows: [
    row(2, 'Gelano', { quantity: 1, outlet: 'crush', value: 50_000, lots: [], coef: { value: 212.5, at: Date.now() / 1000 - 7300 } }),
    row(1, 'Fer', { places: [{ name: 'Kiwi-Bleu', bank: true, count: 200 }, { name: 'Prune', bank: false, count: 30 }], craft: { id: 9, name: 'Substrat', profit: 1500, ready: 4, demand: { lot: 1, sold: 0, unsold: 3, waiting: 0, half: null, verdict: 'slow' } }, demand: { lot: 100, sold: 5, unsold: 0, waiting: 0, half: 5 * 3600, verdict: 'quick' } }),
  ] }
  render(StockModule, { state: sample() })
  expect(await screen.findByText('À briser')).toBeInTheDocument()
  expect(plain()).toContain('Valeur61 200')
  expect(plain()).toMatch(/Fer ?×230 ?à crafter ?À vendre 2 × 100, 3 × 10/)
  expect(plain(), 'le reste attend un clic').not.toContain('Kiwi-Bleu')
  await user.click(screen.getByRole('button', { name: /^Gelano/ }))
  expect(plain()).toContain('Coefficient213 % il y a 2 h')
  await user.click(screen.getByRole('button', { name: /^Fer/ }))
  expect(plain()).toContain('banque de Kiwi-Bleu (200), Prune (30)')
  expect(plain()).toContain('Fabrique Substrat, +1 500 chacun, 4 faisables, mais part mal')
  expect(plain()).toContain('Part vite par 100 : 5 vendus, la moitié en moins de 5 h')
  await user.click(screen.getByRole('button', { name: 'Substrat' }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: '9' })
})
test('un équipement dit ce que valent ses jets, et quand les annonces ont été vues', async () => {
  const fair = (price: number | null, better: number, worse: number) => ({ price, sure: true, better, worse, at: Date.now() / 1000 - 7300 })
  const ring = (id: number, jets: ReturnType<typeof fair>[]) => row(id, `Anneau ${id}`, { quantity: jets.length, lots: [[1, jets.length]], jets })
  stash.rows = [ring(1, [fair(45_000, 2, 9), fair(30_000, 11, 0)]), ring(2, [fair(null, 0, 9)]), ring(3, [fair(null, 1, 9)])]
  render(StockModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Anneau 1/ }))
  expect(plain()).toContain('Jets égaux45 000, 30 000, vu il y a 2 h')
  await user.click(screen.getByRole('button', { name: /^Anneau 2/ }))
  expect(plain()).toContain('Jets égauxaucun aussi bon en vente, vu il y a 2 h')
  await user.click(screen.getByRole('button', { name: /^Anneau 3/ }))
  expect(plain(), 'un prix sans rapport : rien à dire').not.toContain('Jets égaux')
})
test('un vieux coefficient ne fait plus briser : il demande à vérifier', async () => {
  stash.rows = [row(2, 'Gelano', { coef: { value: 400, at: Date.now() / 1000 - 3 * 86_400 - 9 } })]
  render(StockModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Gelano.*À vendre/ }))
  expect(plain()).toContain('Coefficient400 % il y a 3 j')
  expect(screen.getByText(/^400\s%/)).toHaveClass('bad')
  stash.rows = [row(2, 'Gelano', { outlet: 'crush', coef: { value: 90, at: Date.now() / 1000 - 3 * 86_400 - 9 } })]
  render(StockModule, { state: sample() })
  expect(await screen.findByText('à vérifier'), 'sans ouvrir la ligne').toBeInTheDocument()
})
test('ce qui ne se vend pas d’un coup est dit', async () => {
  stash.rows = [row(1, 'Fer', { quantity: 1000, lots: [[1, 50]] }), row(2, 'Orge', { lots: [], estimated: true })]
  render(StockModule, { state: sample() })
  await screen.findByText('Valeur')
  expect(plain()).toContain("À vendre à l'unité, 50 sur 1 000")
  expect(plain()).toContain('≈ 11 200')
})
test('« Je garde » écarte un objet, et s’en souvient', async () => {
  stash = { more: 0, total: 11_200, unpriced: 0, rows: [row(1, 'Fer')] }
  const { unmount } = render(StockModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Fer/ }))
  await user.click(screen.getByRole('button', { name: 'Je garde : Fer' }))
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith('stock_advice', { kept: [1], offering: null }))
  unmount()
  render(StockModule, { state: sample() })
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith('stock_advice', { kept: [1], offering: null }))
  await user.click(await screen.findByRole('button', { name: 'Ne plus garder' }))
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith('stock_advice', { kept: [], offering: null }))
})
test('l’offrande du jour garde sa part', async () => {
  const state = sample()
  state.settings.panels.almanax.enabled = true
  invoke.mockImplementation((async (c: string) => (c === 'stock_advice' ? stash : demo[c as 'desk_get'])) as never)
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
  render(StockModule, { state })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('stock_advice', { kept: [], offering: expect.objectContaining({ heads: expect.any(Number) }) }))
})
test('sans stock, il dit comment il arrive', async () => {
  render(StockModule, { state: sample() })
  expect(await screen.findByText('Pas encore de stock')).toBeInTheDocument()
  expect(screen.getByRole('button', { name: "Activer l'écoute réseau" })).toBeInTheDocument()
  expect(plain(), 'le risque est dit avant le clic').toContain('Ankama peut y voir une infraction')
})
