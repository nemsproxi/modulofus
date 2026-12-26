import { cleanup, render, screen } from '@testing-library/svelte'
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
  // Les runes valent moins que l'objet : la ligne le dit au lieu de laisser lire un signe moins.
  expect(plain()).toMatch(/−9 986 ?à vendre/)
})
test('mes objets : ceux d’un autre serveur ne comptent pas, et ça se dit', async () => {
  replies.crush_owned = { ...demo.crush_owned, elsewhere: true }
  render(CrushModule, { state: sample() })
  expect(await screen.findByText(/Sans les équipements de tes personnages d'un autre serveur/)).toBeInTheDocument()
  cleanup()
  replies.crush_owned = { list: [], elsewhere: true }
  render(CrushModule, { state: sample() })
  expect(await screen.findByText(/d'un autre serveur/)).toBeInTheDocument()
  expect(screen.queryByText(/Active Écoute réseau/)).toBeNull()
})
test('la fiche : focus conseillé, seuil et coefficient', async () => {
  render(CrushModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: ring.name }))
  expect(await screen.findByText('à choisir')).toBeInTheDocument()
  expect(plain()).toContain("Avec focus52 240 Sans focus34 473 L'objet coûte23 960 Gain+28 280 kamas")
  expect(plain(), 'le meilleur focus en premier').toMatch(/Selon le focus choisi ?Portéeà choisir/)
  expect(screen.queryByText('Dommage')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Voir les 7 focus' }))
  expect(screen.getByText('Dommage')).toBeInTheDocument()
  expect(plain()).toMatch(/Rentable à partir de [\d ,]+ %/)
  const field = screen.getByLabelText('Coefficient (%)')
  await user.clear(field)
  await user.type(field, '87,5{Enter}')
  expect(invoke).toHaveBeenCalledWith('crush_coef', { id: ring.id, value: 87.5 })
})
test('un coefficient de plus d’un jour est compté avec prudence, puis oublié', async () => {
  const day = 86_400
  const old = { ...demo.crush_sheet!, coef: { value: 212.5, at: demo.now - 3 * day }, trust: 'old', used: 100, best: 24_580, profit: 620 }
  replies.crush_ranking = [old, { ...old, item: { ...ring, id: 2, name: 'Gelano' }, coef: { value: 212.5, at: demo.now - 9 * day }, trust: 'unknown', profit: null }]
  replies.crush_sheet = old
  render(CrushModule, { state: sample() })
  await user.click(await screen.findByRole('tab', { name: 'À briser' }))
  await screen.findByRole('button', { name: 'Gelano' })
  expect(plain()).toMatch(/213 % il y a 3 j, à vérifier, compté à 100 %, focus Portée ≈ \+620/)
  expect(plain()).toMatch(/213 % il y a 9 j, trop vieux pour compter, focus Portée dès 97,5 %/)
  await user.click(screen.getByRole('button', { name: ring.name }))
  expect(await screen.findByText('relevé il y a 3 j, à vérifier, compté à 100 %')).toBeInTheDocument()
  expect(plain()).toContain('Gain≈ +620 kamas')
})
test('runes : fusion et prix à voir', async () => {
  render(CrushModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Runes' }))
  expect(await screen.findByText('Rune Pa Fo', { exact: false })).toBeInTheDocument()
  expect(plain()).toContain('3 Rune Fo : 285, vendue 411')
  expect(screen.getByRole('button', { name: 'Copier Rune Sa' })).toBeInTheDocument()
})
test('rien encore : on explique comment ça se remplit', async () => {
  replies.crush_owned = { list: [], elsewhere: false }
  render(CrushModule, { state: sample() })
  expect(await screen.findByText(/tes équipements arrivent ici/)).toBeInTheDocument()
})
test('recliquer sur l’onglet ouvert ne vide pas la liste', async () => {
  render(CrushModule, { state: sample() })
  const tab = screen.getByRole('tab', { name: 'Mes objets' })
  expect((await screen.findAllByRole('button', { name: /Anneau Ouroboulos/ })).length).toBeGreaterThan(0)
  await user.click(tab)
  expect(screen.getAllByRole('button', { name: /Anneau Ouroboulos/ }).length).toBeGreaterThan(0)
})
