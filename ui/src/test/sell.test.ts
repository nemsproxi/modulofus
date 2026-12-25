import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import SellModule from '../lib/SellModule.svelte'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
let status: Record<string, unknown>
const notes = [
  { name: 'Caleçon Brun', item: 1, lot: 1, price: 10_440, verdict: { change: 10_299 }, count: 5 },
  { name: 'Bave de Mol Usk', item: 2, lot: 1, price: 7970, verdict: 'best', count: 1 },
  { name: 'Fer', item: 3, lot: 100, price: 3000, verdict: { tooLow: 900 }, count: 1 },
]
beforeEach(() => {
  localStorage.clear()
  status = { running: false, simulate: false, changes: 0, notes: [], end: null, finished: false }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'sell_status' ? status : undefined)) as never)
})
const plain = () => document.body.textContent!.replace(/\s/g, ' ')

test('on vérifie d’abord : impossible d’appliquer sans avoir vu la liste', async () => {
  render(SellModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Vérifier mes prix' }))
  expect(invoke).toHaveBeenCalledWith('sell_start', { floor: 70, most: 30, simulate: true })
  expect(screen.queryByRole('button', { name: 'Appliquer' })).toBeNull()
  expect(plain()).toContain('ton compte peut être banni')
})
test('liste vérifiée : baisses, taxe, prix laissés, puis appliquer', async () => {
  status = { running: false, simulate: true, changes: 0, notes, end: 'Toute la liste a été vue.', finished: true }
  render(SellModule, { state: sample() })
  await screen.findByText('À baisser')
  expect(plain()).toMatch(/5 × Caleçon Brun\s*10 440\s*10 299/)
  expect(plain()).toContain('environ 1 030 kamas')
  expect(plain()).toContain('il faudrait 900, sous ton minimum')
  await user.click(screen.getByRole('button', { name: 'Appliquer' }))
  expect(invoke).toHaveBeenCalledWith('sell_start', { floor: 70, most: 30, simulate: false })
})
test('une vérification interrompue ne permet pas d’appliquer', async () => {
  status = { running: false, simulate: true, changes: 0, notes, end: 'Arrêté par toi.', finished: false }
  render(SellModule, { state: sample() })
  await screen.findByText(/Arrêté par toi/)
  expect(screen.queryByRole('button', { name: 'Appliquer' })).toBeNull()
})
test('en cours : on peut arrêter', async () => {
  status = { running: true, simulate: false, changes: 3, notes, end: null, finished: false }
  render(SellModule, { state: sample() })
  expect(await screen.findByText(/3 prix changés/)).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Arrêter' }))
  expect(invoke).toHaveBeenCalledWith('sell_stop')
})
