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
  quantity: 230, outlet: 'sell', value: 11_200, lots: [[100, 2], [10, 3]], estimated: false, old: false, careful: false, craft: null, places: [], ...more,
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
    row(2, 'Gelano', { quantity: 1, outlet: 'crush', value: 50_000, lots: [] }),
    row(1, 'Fer', { places: [{ name: 'Kiwi-Bleu', bank: true, count: 200 }, { name: 'Prune', bank: false, count: 30 }], craft: { id: 9, name: 'Substrat', profit: 1500, ready: 4 } }),
  ] }
  render(StockModule, { state: sample() })
  expect(await screen.findByText('À briser')).toBeInTheDocument()
  expect(plain()).toContain('Ce que tu peux en tirer61 200')
  expect(plain()).toContain('À vendre en 2 × 100, 3 × 10banque de Kiwi-Bleu (200), Prune (30)')
  expect(plain()).toContain('+1 500 chacun, 4 faisables')
  await user.click(screen.getByRole('button', { name: 'Substrat' }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: '9' })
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
})
