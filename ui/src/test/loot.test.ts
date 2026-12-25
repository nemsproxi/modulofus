import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import LootModule from '../lib/LootModule.svelte'
import SessionModule from '../lib/SessionModule.svelte'
import type { Purse } from '../workshop'
import { perHour } from '../lib/desk'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const plain = (e: HTMLElement) => e.textContent!.replace(/\s+/g, ' ')
let sessions: unknown[]
let purse: Purse | undefined
beforeEach(() => {
  sessions = []
  invoke.mockReset()
  purse = undefined
  invoke.mockImplementation((async (c: string) => (c === 'desk_get' ? { sessions: structuredClone(sessions) } : c === 'purse_get' ? purse : undefined)) as never)
})

test('butin : monstres, taux et zones', async () => {
  render(LootModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'ecailles ouroboulos')
  await user.click(await screen.findByRole('button', { name: "Écailles d'Ouroboulos" }))
  const text = plain(document.body)
  expect(text).toContain('Ouroboulos')
  expect(text).toContain('40 %')
  expect(text).toContain('Dunes des ossements')
  expect(text).toContain('à 100 de prospection')
})
test('butin : zones de récolte', async () => {
  render(LootModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'ginseng')
  await user.click(await screen.findByRole('button', { name: 'Ginseng' }))
  expect(plain(document.body)).toMatch(/À récolter.*Jungle Interdite/)
})
test('butin : rien trouvé', async () => {
  render(LootModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'zzzz')
  expect(await screen.findByText(/Aucun monstre ni zone de récolte connu/)).toBeInTheDocument()
})

test('kamas par heure', () => {
  expect(perHour(1000, 4600, 1800)).toBe(7200)
  expect(perHour(1000, 400, 3600)).toBe(-600)
  expect(perHour(1000, 4600, 20)).toBeNull()
})
test('démarrer une session', async () => {
  render(SessionModule, { state: sample() })
  await user.type(await screen.findByLabelText('Activité'), 'Farm')
  await user.type(screen.getByLabelText('Kamas au départ'), '1,5m{Enter}')
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { startSession: { kamas: 1_500_000, text: 'Farm' } } })
})
test('terminer une session, et voir les anciennes', async () => {
  const now = Math.floor(Date.now() / 1000)
  sessions = [{ startedAt: now - 9000, endedAt: now - 5400, before: 1000, after: 61_000, text: 'Donjons' }, { startedAt: now - 1800, endedAt: null, before: 0, after: null, text: '' }]
  render(SessionModule, { state: sample() })
  expect(await screen.findByText(/^30:0\d$/)).toBeInTheDocument()
  expect(plain(document.body)).toMatch(/Donjons.*\+60 000 kamas.*\+60 000 par heure/)
  await user.type(screen.getByLabelText('Kamas maintenant'), '0{Enter}')
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { endSession: { kamas: 0 } } })
})
test('montant illisible', async () => {
  render(SessionModule, { state: sample() })
  await user.type(await screen.findByLabelText('Kamas au départ'), 'beaucoup{Enter}')
  expect(screen.getByText('Montant illisible. Exemples : 250000, 12k, 1,5m')).toBeInTheDocument()
})

/** Écoute réseau active, et deux personnages sur trois déjà suivis. */
function listening(more: Partial<Purse> = {}) {
  purse = { hands: [{ name: 'Kiwi-Bleu', kamas: 1_200_000, today: 200_000 }, { name: 'Prune', kamas: 300_000, today: 0 }], days: [{ at: 1_798_200_000, gain: 200_000 }], heard: ['Kiwi-Bleu'], run: null, sold: {}, ...more }
  const state = sample()
  state.settings.panels.network.enabled = true
  return state
}
test('avec l’écoute réseau, une session démarre et se termine sans rien taper', async () => {
  const state = listening()
  const { unmount } = render(SessionModule, { state })
  await screen.findByText('Tes kamas')
  expect(screen.queryByLabelText('Kamas au départ')).toBeNull()
  expect(plain(document.body)).toContain('Total1 500 000')
  await user.click(screen.getByRole('button', { name: 'Démarrer' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { startSession: { kamas: 1_500_000, text: '', auto: true } } })
  unmount()

  const start = Math.floor(Date.now() / 1000) - 1800
  sessions = [{ startedAt: start, endedAt: null, before: 1_500_000, after: null, text: '', auto: true }]
  listening({ run: { before: 1_400_000, after: 1_500_000, gains: [['Kiwi-Bleu', 100_000], ['Prune', 0]] }, sold: { [start]: 45_000 } })
  render(SessionModule, { state })
  expect(plain(await screen.findByTestId('won'))).toContain('+100 000 kamas')
  expect(plain(document.body)).toMatch(/\+(200 000|199 \d{3}) par heure/)
  expect(plain(document.body)).toContain('Pas encore suivi : Prune.')
  expect(plain(document.body)).toContain('Vendu en HDV pendant ce temps : 45 000')
  expect(screen.queryByLabelText('Kamas maintenant')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Terminer' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { endSession: { kamas: 1_500_000, before: 1_400_000 } } })
})
test('les kamas se tapent encore, si on préfère ou sans écoute réseau', async () => {
  const state = listening()
  const { unmount } = render(SessionModule, { state })
  await user.click(await screen.findByRole('button', { name: 'Les taper moi-même' }))
  expect(screen.getByLabelText('Kamas au départ')).toBeInTheDocument()
  unmount()
  // Coupée depuis : les derniers montants restent visibles, mais ne servent plus à compter.
  state.settings.panels.network.enabled = false
  render(SessionModule, { state })
  expect(await screen.findByText('Tes kamas')).toBeInTheDocument()
  expect(screen.getByLabelText('Kamas au départ')).toBeInTheDocument()
})
