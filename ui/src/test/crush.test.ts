import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import CrushModule from '../lib/CrushModule.svelte'
import demo from './demo.json'

const user = userEvent.setup()
let replies: Record<string, unknown>
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  replies = structuredClone(demo) as Record<string, unknown>
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => replies[c]) as never)
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
})
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')
const ring = demo.crush_sheet!.item

test('mes objets : briser ou vendre', async () => {
  render(CrushModule, { state: sample() })
  expect(await screen.findByRole('button', { name: ring.name })).toBeInTheDocument()
  expect(plain()).toContain('213 % il y a 2 h')
  expect(plain()).toContain('plutôt que vendre')
})
test('la fiche : focus conseillé, seuil et coefficient', async () => {
  render(CrushModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: ring.name }))
  expect(await screen.findByText('à choisir')).toBeInTheDocument()
  expect(plain()).toMatch(/Rentable à partir de [\d ,]+ %/)
  const field = screen.getByLabelText('Coefficient (%)')
  await user.clear(field)
  await user.type(field, '87,5{Enter}')
  expect(invoke).toHaveBeenCalledWith('crush_coef', { id: ring.id, value: 87.5 })
})
test('runes : fusion et prix à voir', async () => {
  render(CrushModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Runes' }))
  expect(await screen.findByText('Rune Pa Fo', { exact: false })).toBeInTheDocument()
  expect(plain()).toContain('3 Rune Fo : 285, vendue 411')
  expect(screen.getByRole('button', { name: 'Copier Rune Sa' })).toBeInTheDocument()
})
test('rien encore : on explique comment ça se remplit', async () => {
  replies.crush_owned = []
  render(CrushModule, { state: sample() })
  expect(await screen.findByText(/Active Écoute réseau, puis ouvre l'HDV/)).toBeInTheDocument()
})
test('recliquer sur l’onglet ouvert ne vide pas la liste', async () => {
  render(CrushModule, { state: sample() })
  const tab = screen.getByRole('tab', { name: 'Mes objets' })
  expect((await screen.findAllByRole('button', { name: /Anneau Ouroboulos/ })).length).toBeGreaterThan(0)
  await user.click(tab)
  expect(screen.getAllByRole('button', { name: /Anneau Ouroboulos/ }).length).toBeGreaterThan(0)
})
