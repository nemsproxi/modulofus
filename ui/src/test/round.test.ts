import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import CraftModule from '../lib/CraftModule.svelte'
import NextView from '../lib/NextView.svelte'
import type { Leg, Round } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const plain = (e: Element = document.body) => e.textContent!.replace(/\s+/g, ' ')
const leg = (id: number, name: string, more: Partial<Leg> = {}): Leg => ({
  item: { id, name, level: 1, kind: '', icon: 1, equipment: false, craftable: false },
  quantity: 124, lots: [{ size: 100, count: 1, price: 4200 }, { size: 10, count: 2, price: 480 }], total: 5160, estimated: false, old: false, ...more,
})
let round: Round | null
let replies: Record<string, unknown>
beforeEach(() => {
  localStorage.clear()
  round = null
  replies = { ...demo }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => {
    if (c === 'round_buy') round = { legs: [leg(1, 'Fer'), leg(2, 'Sable Fin', { quantity: 30, lots: [{ size: 10, count: 3, price: 600 }], total: 1800, estimated: true, old: true })] }
    if (c === 'round_skip') round!.legs = round!.legs.slice(1)
    if (c === 'round_stop') round = null
    return c === 'round_get' ? structuredClone(round) : replies[c]
  }) as never)
})

test('courses : un nom à la fois, puis la suite', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await user.click(await screen.findByRole('button', { name: 'Faire les courses' }))
  const now = await screen.findByTestId('round')
  expect(plain(now)).toContain('Fer1 × 100 à 4 200, 2 × 10 à 480 ×124')
  expect(screen.queryByText('Objectif'), 'le reste attend').toBeNull()
  expect(plain()).toMatch(/Sable Fin ?×30 ?≈ 1 800/)
  await user.click(screen.getByRole('button', { name: /^Sable Fin/ }))
  expect(invoke).toHaveBeenCalledWith('round_take', { id: 2 })
  await user.click(screen.getByRole('button', { name: 'Passer' }))
  await vi.waitFor(() => expect(plain(screen.getByTestId('round'))).toContain('Sable Fin3 × 10 à ≈ 600'))
  expect(screen.queryByText('Ensuite')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Arrêter' }))
  expect(await screen.findByText('Objectif')).toBeInTheDocument()
})
test('sans rien pour voir les achats, il le dit', async () => {
  const state = sample()
  state.settings.panels.network.enabled = state.settings.panels.screen.enabled = false
  round = { legs: [leg(1, 'Fer')] }
  render(CraftModule, { state })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  expect(await screen.findByRole('button', { name: "Activer l'écoute réseau" })).toBeInTheDocument()
})
test('près de la souris : le suivant, puis la fin', async () => {
  const { rerender } = render(NextView, { next: { leg: leg(1, 'Fer', { lots: [{ size: 10, count: 3, price: null }, { size: 1, count: 4, price: 60 }], quantity: 34 }) } })
  expect(plain()).toContain('Fer×343 × 10, 4 à 60')
  await rerender({ next: { leg: null } })
  expect(plain()).toContain('Tournée finie')
})
