import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import CraftModule from '../lib/CraftModule.svelte'
import JobsModule from '../lib/JobsModule.svelte'
import StockModule from '../lib/StockModule.svelte'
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
    if (c === 'round_buy') round = { kind: 'buy', who: null, legs: [leg(1, 'Fer'), leg(2, 'Sable Fin', { quantity: 30, lots: [{ size: 10, count: 3, price: 600 }], total: 1800, estimated: true, old: true })] }
    if (c === 'round_sell') {
      if (replies.round_sell) throw 'Rien à vendre.'
      round = { kind: 'sell', who: 'Prune', legs: [leg(1, 'Fer', { quantity: 104, lots: [{ size: 100, count: 1, price: null }, { size: 1, count: 4, price: null }] }), leg(2, 'Orge')] }
    }
    if (c === 'round_check') round = { kind: 'check', who: null, legs: [leg(1, 'Fer', { quantity: 0, lots: [], total: 505, old: true }), leg(2, 'Orge', { quantity: 0, lots: [], total: null })] }
    if (c === 'round_done') return replies.round_done ?? null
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
  expect(plain(now)).toMatch(/Fer ×124 1 × 100 ?4 200 ?2 × 10 ?480/)
  expect(screen.getByText(/^Total ≈ 6\s960$/), 'ce que coûte toute la tournée').toBeInTheDocument()
  expect(screen.queryByText('Objectif'), 'le reste attend').toBeNull()
  expect(plain()).toMatch(/Sable Fin ?×30 ?≈ 1 800/)
  await user.click(screen.getByRole('button', { name: /^Sable Fin/ }))
  expect(invoke).toHaveBeenCalledWith('round_take', { id: 2 })
  await user.click(screen.getByRole('button', { name: 'Passer' }))
  await vi.waitFor(() => expect(plain(screen.getByTestId('round'))).toMatch(/Sable Fin ×30 3 × 10 ?≈ 600/))
  expect(screen.queryByText('Ensuite')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Arrêter' }))
  expect(await screen.findByText('Objectif')).toBeInTheDocument()
})
test('ventes : le personnage, son objet, et sans ceux que le joueur garde', async () => {
  localStorage.setItem('gardes', '[7]')
  render(StockModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Faire les ventes' }))
  expect(invoke).toHaveBeenCalledWith('round_sell', { kept: [7], offering: null })
  const now = await screen.findByTestId('round')
  expect(plain(now)).toMatch(/Prune ?Fer ×104 1 × 100 ?4 à l'unité/)
  expect(screen.getByText('Ensuite')).toBeInTheDocument()
  expect(screen.queryByText('Valeur')).toBeNull()
  // Une vente en cours ne cache pas les courses.
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  expect(await screen.findByText('Objectif')).toBeInTheDocument()
})
test('ventes : les jets d’un équipement disent leur prix, ceux du personnage qui vend', async () => {
  replies.gear_worth = [{ price: 45_000, sure: true, better: 2, worse: 9, at: Date.now() / 1000 - 7300 }]
  const equipment = leg(7, 'Gelano', { quantity: 1, lots: [{ size: 1, count: 1, price: null }] })
  equipment.item.equipment = true
  round = { kind: 'sell', who: 'Prune', legs: [equipment, leg(1, 'Fer')] }
  render(StockModule, { state: sample() })
  await vi.waitFor(() => expect(plain(screen.getByTestId('round'))).toMatch(/Prune ?Gelano ?Jets égaux : 45 000 ?×/))
  expect(invoke).toHaveBeenCalledWith('gear_worth', { id: 7, who: 'Prune' })
  await user.click(screen.getByRole('button', { name: 'Passer' }))
  await vi.waitFor(() => expect(plain(screen.getByTestId('round'))).toContain('Fer'))
  expect(plain()).not.toContain('Jets égaux')
})
test('ventes refusées : la raison est dite ; sans personnage connu, rien à lancer', async () => {
  replies.round_sell = 'refus'
  const { unmount } = render(StockModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Faire les ventes' }))
  expect(await screen.findByText('Rien à vendre.')).toBeInTheDocument()
  unmount()
  replies.stock_advice = { ...demo.stock_advice, rows: demo.stock_advice.rows.map((r) => ({ ...r, places: [] })) }
  render(StockModule, { state: sample() })
  await screen.findByText('Valeur')
  expect(screen.queryByRole('button', { name: 'Faire les ventes' })).toBeNull()
})
test('sans rien pour voir les achats, il le dit', async () => {
  const state = sample()
  state.settings.panels.network.enabled = state.settings.panels.screen.enabled = false
  round = { kind: 'buy', who: null, legs: [leg(1, 'Fer')] }
  render(CraftModule, { state })
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  expect(await screen.findByRole('button', { name: "Activer l'écoute réseau" })).toBeInTheDocument()
})
test('prix à revoir : lancés d’un clic, sans quantité ni total, à leur place', async () => {
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Prix' }))
  await user.click(await screen.findByRole('button', { name: 'Revoir les prix' }))
  const now = await screen.findByTestId('round')
  expect(plain(now)).toMatch(/^\s*Fer ?Avant : 505\s*$/)
  expect(plain()).toMatch(/Ensuite ?1 prix ?Orge ?prix \?/)
  expect(screen.queryByText(/×0|Total/)).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Passer' }))
  await vi.waitFor(() => expect(plain(screen.getByTestId('round'))).toMatch(/Orge ?Prix inconnu/))
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  expect(await screen.findByText('Objectif'), 'elle ne cache pas les courses').toBeInTheDocument()
})
test('métiers : les prix qui manquent se revoient d’un clic', async () => {
  render(JobsModule, { state: sample() })
  await user.click(await screen.findByText('Prix manquants'))
  await user.click(screen.getByRole('button', { name: 'Revoir les prix' }))
  expect(invoke).toHaveBeenCalledWith('round_check', { items: demo.job_plan.toCheck.map((c) => c.item.id) })
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: 'review' })
})
test('près de la souris : le suivant, puis la fin', async () => {
  const { rerender } = render(NextView, { next: { leg: leg(1, 'Fer', { lots: [{ size: 10, count: 3, price: null }, { size: 1, count: 4, price: 60 }], quantity: 34 }) } })
  expect(plain()).toMatch(/Fer ?3 × 10, 4 à 60/)
  await rerender({ next: { leg: leg(1, 'Fer', { lots: [{ size: 1, count: 23, price: null }], quantity: 23 }) } })
  expect(plain(), 'la quantité ne se lit que là').toMatch(/Fer ?23 à l'unité/)
  await rerender({ next: { leg: leg(1, 'Fer', { lots: [{ size: 1, count: 23, price: null }], quantity: 23 }), who: 'Prune' } })
  expect(plain(), 'chez qui il est').toMatch(/Fer ?Prune : 23 à l'unité/)
  await rerender({ next: { leg: leg(1, 'Fer', { lots: [], quantity: 0 }) } })
  expect(plain()).toMatch(/Fer ?Prix à revoir/)
  await rerender({ next: { leg: null } })
  expect(plain()).toContain('Tournée finie')
  await rerender({ next: { leg: null, kind: 'sell', next: null } })
  expect(plain()).toMatch(/^ ?Ventes finies ?$/)
  await rerender({ next: { leg: null, kind: 'buy', next: leg(1, 'Gelano').item } })
  expect(plain(), 'et la suite').toMatch(/Courses finies ?À fabriquer : Gelano/)
})

/** Le moteur vient de finir la tournée, et l'atelier le dit : hors de l'appli, un onglet rouvert le relit. */
const finish = async () => { round = null; replies.round_done = 'sell'; await vi.advanceTimersByTimeAsync(60_000) }
test('ventes finies : les courses s’il en reste, sinon la fournée, sinon rien', async () => {
  const state = sample()
  state.settings.panels.ideas.enabled = true
  vi.useFakeTimers({ shouldAdvanceTime: true })
  try {
    const quick = userEvent.setup({ advanceTimers: vi.advanceTimersByTime })
    const sell = async () => { await quick.click(await screen.findByRole('button', { name: 'Faire les ventes' })); await screen.findByTestId('round') }
    render(StockModule, { state })
    await sell()
    await finish()
    await quick.click(await screen.findByRole('button', { name: 'Ventes finies Faire les courses' }))
    expect(invoke).toHaveBeenCalledWith('round_buy')
    expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: 'shopping' })
    replies.craft_shopping = { ...demo.craft_shopping, buy: [] }
    await sell()
    expect(screen.queryByRole('button', { name: /^Ventes finies/ })).toBeNull()
    await finish()
    await quick.click(await screen.findByRole('button', { name: 'Ventes finies Fournée du jour' }))
    expect(invoke).toHaveBeenCalledWith('open_on', { id: 'ideas', target: 'batch' })
    replies.craft_batch = { picks: [], outlay: 0, profit: 0, lack: 'kamas' }
    await sell()
    await finish()
    await screen.findByText('Valeur')
    expect(screen.queryByRole('button', { name: /^Ventes finies/ }), 'aucune suite').toBeNull()
  } finally { vi.useRealTimers() }
})
test('une tournée arrêtée, ici ou d’ailleurs, n’enchaîne sur rien', async () => {
  const state = sample()
  state.settings.panels.ideas.enabled = true
  vi.useFakeTimers({ shouldAdvanceTime: true })
  try {
    const quick = userEvent.setup({ advanceTimers: vi.advanceTimersByTime })
    render(StockModule, { state })
    for (const stop of [
      async () => { await quick.click(screen.getByRole('button', { name: 'Arrêter' })) },
      // Depuis la recherche, ou près de l'horloge.
      async () => { round = null; await vi.advanceTimersByTimeAsync(60_000) },
    ]) {
      await quick.click(await screen.findByRole('button', { name: 'Faire les ventes' }))
      await screen.findByTestId('round')
      await stop()
      await screen.findByText('Valeur')
      expect(screen.queryByRole('button', { name: /^Ventes finies/ })).toBeNull()
    }
  } finally { vi.useRealTimers() }
})
