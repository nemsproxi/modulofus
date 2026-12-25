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
  { name: 'Gelano', item: 4, lot: 1, price: 5_000_000, verdict: { tooFar: 299_999 }, count: 1 },
  { name: 'Orge', item: 5, lot: 10, price: 500, verdict: { change: 449 }, count: 1 },
]
beforeEach(() => {
  localStorage.clear()
  status = { running: false, checking: false, account: '', changes: 0, notes: [], end: null, finished: false, can_apply: true }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'sell_status' ? status : undefined)) as never)
})
const plain = () => document.body.textContent!.replace(/\s/g, ' ')
function show(network = true) {
  const state = sample()
  state.settings.panels.network.enabled = network
  render(SellModule, { state })
}
const checked = () => (status = { running: false, checking: true, account: 'Kiwi', changes: 0, notes, end: 'Toute la liste a été vue.', finished: true, can_apply: true })

test('on vérifie d’abord : impossible d’appliquer sans avoir vu la liste', async () => {
  show()
  await user.click(await screen.findByRole('button', { name: 'Vérifier mes prix' }))
  expect(invoke).toHaveBeenCalledWith('sell_check', { floor: 70 })
  expect(screen.queryByRole('button', { name: /Appliquer/ })).toBeNull()
  expect(plain()).toContain('ton compte peut être banni')
})
test('sans l’écoute réseau, rien ne se lance', async () => {
  show(false)
  expect(await screen.findByText(/Active d'abord le module/)).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: 'Vérifier mes prix' })).toBeNull()
})
test('liste vérifiée : baisses, taxe, prix laissés, et seulement ce qui est coché est appliqué', async () => {
  checked()
  show()
  await screen.findByText('À baisser, Kiwi')
  expect(plain()).toMatch(/5 × Caleçon Brun\s*10 440\s*10 299/)
  expect(plain()).toContain('environ 1 039 kamas')
  expect(plain()).toContain('il faudrait 900, sous ton minimum')
  expect(plain()).toContain('il faudrait 299 999, plus de 30 % de baisse')
  await user.click(screen.getByRole('checkbox', { name: /Orge/ }))
  expect(plain()).toContain('environ 1 030 kamas')
  await user.click(screen.getByRole('button', { name: 'Appliquer 5 prix' }))
  expect(invoke).toHaveBeenCalledWith('sell_apply', { keys: [{ item: 1, lot: 1, price: 10_440 }], most: 30 })
  expect(screen.queryByRole('button', { name: /Appliquer/ })).toBeNull()
})
test('changer le minimum demande de vérifier de nouveau', async () => {
  checked()
  show()
  await screen.findByRole('button', { name: 'Appliquer 6 prix' })
  const field = screen.getByLabelText('Jamais sous ce % du prix moyen')
  await user.clear(field)
  await user.type(field, '90{Enter}')
  expect(screen.queryByRole('button', { name: /Appliquer/ })).toBeNull()
})
test('une vérification interrompue ne permet pas d’appliquer', async () => {
  status = { ...checked(), end: 'Arrêté par toi.', finished: false }
  show()
  await screen.findByText(/Arrêté par toi/)
  expect(screen.queryByRole('button', { name: /Appliquer/ })).toBeNull()
})
test('en cours : on peut arrêter', async () => {
  status = { running: true, checking: false, account: 'Kiwi', changes: 3, notes, end: null, finished: false, can_apply: true }
  show()
  expect(await screen.findByText(/3 prix changés/)).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Arrêter' }))
  expect(invoke).toHaveBeenCalledWith('sell_stop')
})
test('tant que l’application est fermée : on copie les prix', async () => {
  status = { ...checked(), can_apply: false }
  show()
  await user.click(await screen.findByRole('button', { name: /Copier 10.299, Caleçon Brun/ }))
  expect(await navigator.clipboard.readText()).toBe('10299')
  expect(await screen.findByText('Copié : 10299')).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: /Appliquer/ })).toBeNull()
  expect(screen.queryByRole('checkbox')).toBeNull()
  expect(plain()).toContain('ne change pas encore les prix à ta place')
})
