import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import StockModule from '../lib/StockModule.svelte'
import type { Stash, StockRow } from '../workshop'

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
  expect(await screen.findByText('À briser, coefficient 213 % il y a 2 h')).toBeInTheDocument()
  expect(plain()).toContain('Ce que tu peux en tirer61 200')
  expect(plain()).toContain('À vendre en 2 × 100, 3 × 10 banque de Kiwi-Bleu (200), Prune (30)')
  expect(plain()).toContain('+1 500 chacun, 4 faisables, mais les tiens se vendent mal')
  expect(plain()).toContain('Part vite par 100 : 5 vendus, la moitié en moins de 5 h')
  await user.click(screen.getByRole('button', { name: 'Substrat' }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: '9' })
})
test('un vieux coefficient ne fait plus briser : il demande à vérifier', async () => {
  stash.rows = [row(2, 'Gelano', { coef: { value: 400, at: Date.now() / 1000 - 3 * 86_400 - 9 } })]
  render(StockModule, { state: sample() })
  expect(await screen.findByText(/Peut-être mieux à briser : coefficient 400 % il y a 3 j, à vérifier/)).toBeInTheDocument()
})
test('ce qui ne se vend pas d’un coup est dit', async () => {
  stash.rows = [row(1, 'Fer', { quantity: 1000, lots: [[1, 50]] }), row(2, 'Orge', { lots: [], estimated: true })]
  render(StockModule, { state: sample() })
  await screen.findByText('Ce que tu peux en tirer')
  expect(plain()).toContain("À vendre à l'unité, 50 sur 1 000")
  expect(plain()).toContain('≈ 11 200')
})
test('« Je garde » écarte un objet, et s’en souvient', async () => {
  stash = { more: 0, total: 11_200, unpriced: 0, rows: [row(1, 'Fer')] }
  const { unmount } = render(StockModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Je garde : Fer' }))
  expect(invoke).toHaveBeenLastCalledWith('stock_advice', { kept: [1] })
  unmount()
  render(StockModule, { state: sample() })
  expect(invoke).toHaveBeenLastCalledWith('stock_advice', { kept: [1] })
  await user.click(await screen.findByRole('button', { name: 'Tout revoir' }))
  expect(invoke).toHaveBeenLastCalledWith('stock_advice', { kept: [] })
})
test('sans stock, il dit comment il arrive', async () => {
  render(StockModule, { state: sample() })
  expect(await screen.findByText(/Ton stock arrive tout seul/)).toBeInTheDocument()
  expect(screen.getByRole('button', { name: "Activer l'écoute réseau" })).toBeInTheDocument()
  expect(plain(), 'le risque est dit avant le clic').toContain('Ankama peut y voir une infraction')
})
