import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import LootModule from '../lib/LootModule.svelte'
import FortuneView from '../lib/FortuneView.svelte'
import SessionModule from '../lib/SessionModule.svelte'
import { shell } from '../lib/shell.svelte'
import { place, since } from '../lib/fortune'
import type { Fortune, Purse } from '../workshop'
import { perHour } from '../lib/desk'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const plain = (e: HTMLElement) => e.textContent!.replace(/\s+/g, ' ')
let sessions: unknown[]
let purse: Purse | undefined
let fortune: Fortune | undefined
beforeEach(() => {
  sessions = []
  invoke.mockReset()
  purse = fortune = undefined
  invoke.mockImplementation((async (c: string) => (c === 'desk_get' ? { sessions: structuredClone(sessions) } : c === 'purse_get' ? purse : c === 'fortune_get' ? fortune : undefined)) as never)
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
  expect(await screen.findByText('Aucune source connue')).toBeInTheDocument()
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
  expect(plain(document.body)).toMatch(/Donjons.*\+60 000.*\+60 000 \/ h/)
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
  purse = { hands: [{ name: 'Kiwi-Bleu', kamas: 1_200_000, today: 200_000, at: 1_798_200_000 }, { name: 'Prune', kamas: 300_000, today: 0, at: 1_798_200_000 }], asleep: [], days: [{ at: 1_798_200_000, gain: 200_000 }], heard: ['Kiwi-Bleu'], run: null, sold: {}, ...more }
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
  expect(plain(document.body)).toContain('Pas encore comptés : Prune')
  expect(plain(document.body)).toContain('Vendu en HDV : 45 000')
  expect(screen.queryByLabelText('Kamas maintenant')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Terminer' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { endSession: { kamas: 1_500_000, before: 1_400_000 } } })
})
test('un personnage pas vu depuis longtemps garde ses kamas, avec leur âge, et se retire', async () => {
  const state = listening({ asleep: [{ name: 'Mangue', kamas: 45_000, today: 0, at: Math.floor(Date.now() / 1000) - 120 * 86_400 }] })
  render(SessionModule, { state })
  expect(await screen.findByText('il y a 120 j')).toBeInTheDocument()
  expect(plain(document.body)).toContain('Total1 545 000')
  expect(screen.getAllByRole('button', { name: /^Retirer : / }), 'pas les autres').toHaveLength(1)
  await user.click(screen.getByRole('button', { name: 'Retirer : Mangue' }))
  expect(invoke).toHaveBeenLastCalledWith('purse_forget', { name: 'Mangue' })
})
test('fortune : total, gains, courbe et ce qui la compose', async () => {
  const day = 86_400
  const now = Math.floor(Date.now() / 1000)
  const state = listening()
  fortune = { total: 13_100_000, kamas: 1_500_000, stock: 10_000_000, sale: 1_000_000, vault: 600_000, asks: [], rough: true,
    curve: [{ at: now - 8 * day, total: 9_000_000, rough: false }, { at: now - 3 * day, total: 12_800_000, rough: false }, { at: now, total: 13_100_000, rough: true }],
    gains: [{ days: 3, amount: -300_000, rough: true }, { days: 8, amount: 3_500_000, rough: false }] }
  render(SessionModule, { state })
  expect(plain(await screen.findByTestId('fortune'))).toBe('≈ 13 100 000')
  const start = screen.getByRole('button', { name: 'Démarrer' })
  expect(screen.getByTestId('fortune').compareDocumentPosition(start) & Node.DOCUMENT_POSITION_FOLLOWING, "la fortune d'abord").toBeTruthy()
  expect(plain(document.body)).toContain('≈ −300 000 en 3 jours')
  expect(plain(document.body)).toContain('+3 500 000 en 8 jours')
  expect(plain(document.body)).toMatch(/Kamas ?1 500 000 ?Stock ?10 M ?En vente ?1 000 000 ?Kamas en banque : ≈ 600 000/)
  await user.click(screen.getByRole('button', { name: "J'ai tout retiré" }))
  expect(invoke).toHaveBeenLastCalledWith('vault_empty')
  await waitFor(() => expect(screen.getByRole('button', { name: 'Annuler' })).toBeEnabled())
  await user.click(screen.getByRole('button', { name: 'Annuler' }))
  expect(invoke).toHaveBeenLastCalledWith('vault_refill')
  expect(screen.queryByRole('button', { name: 'Annuler' })).toBeNull()
  expect(screen.queryByText('Total'), 'un seul total').toBeNull()
  // Au clavier, chaque jour se lit.
  const slider = screen.getByRole('slider', { name: 'Fortune jour par jour' })
  expect(slider).toHaveAttribute('aria-valuetext', expect.stringMatching(/^Aujourd'hui : ≈/))
  await fireEvent.input(slider, { target: { value: '1' } })
  expect(plain(document.body)).toMatch(/\d+ \S+ 12 800 000/)
})
test('kamas sortis d’un sac : une question à la fois, et une réponse se défait', async () => {
  vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'], now: new Date(2026, 11, 26, 23, 0) })
  try {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime })
    const state = listening()
    const at = (day: number, h: number) => new Date(2026, 11, day, h, 5).getTime() / 1000
    fortune = { total: 5, kamas: 5, stock: 0, sale: 0, vault: 600_000, rough: true, curve: [{ at: at(26, 23), total: 5, rough: true }], gains: [],
      asks: [{ n: 9, name: 'Prune', at: at(26, 21), amount: 5_000_000 }, { n: 4, name: 'Kiwi-Bleu', at: at(25, 8), amount: 300_000 }] }
    render(SessionModule, { state })
    await vi.advanceTimersByTimeAsync(1)
    expect(plain(document.body)).toContain('Prune, 21 h 055 000 000 en banque ?')
    expect(plain(document.body), 'une seule').not.toContain('300 000 en banque ?')
    await user.dblClick(screen.getByRole('button', { name: 'Non, dépensés' }))
    const sent = () => invoke.mock.calls.filter(([c]) => c.startsWith('vault')).map(([c, a]) => [c, a])
    expect(sent(), 'le second clic ne répond à rien').toEqual([['vault_settle', { n: 9, banked: false }]])
    expect(plain(document.body)).toMatch(/Kiwi-Bleu, 25 déc\., 8 h 05300 000 en banque \?.*5 000 000 dépensés Annuler/)
    expect(screen.queryByRole('button', { name: "J'ai tout retiré" }), 'à la place de la banque, sans rien pousser').toBeNull()
    expect(screen.getByRole('button', { name: 'Annuler' }), 'ni ne la défait').toBeDisabled()
    await vi.advanceTimersByTimeAsync(800)
    await user.click(screen.getByRole('button', { name: 'Annuler' }))
    expect(sent().at(-1)).toEqual(['vault_settle', { n: 9, banked: null }])
    expect(plain(document.body)).toContain('Prune, 21 h 055 000 000 en banque ?')
    await vi.advanceTimersByTimeAsync(800)
    await user.click(screen.getByRole('button', { name: 'Oui, en banque' }))
    await vi.advanceTimersByTimeAsync(800)
    await user.click(screen.getByRole('button', { name: 'Oui, en banque' }))
    expect(sent().slice(-2)).toEqual([['vault_settle', { n: 9, banked: true }], ['vault_settle', { n: 4, banked: true }]])
    expect(screen.queryByRole('button', { name: 'Oui, en banque' })).toBeNull()
    await vi.advanceTimersByTimeAsync(10_000)
    expect(screen.queryByRole('button', { name: 'Annuler' })).toBeNull()
    expect(plain(document.body), 'sous la souris, rien ne remonte').toContain('300 000 en banque')
    await fireEvent.pointerLeave(document.documentElement)
    await vi.advanceTimersByTimeAsync(1)
    expect(plain(document.body)).not.toContain('300 000 en banque')
  } finally { vi.useRealTimers() }
})
test('une question n’arrive pas sous la souris : elle attend qu’elle sorte', async () => {
  const base = { total: 5, kamas: 5, stock: 0, sale: 0, vault: 0, rough: true, curve: [{ at: 1, total: 5, rough: true }], gains: [], asks: [] as Fortune['asks'] }
  const { rerender } = render(FortuneView, { fortune: base })
  await fireEvent.pointerOver(document.body)
  const more = { ...base, vault: 600_000, asks: [{ n: 9, name: 'Prune', at: 1, amount: 5_000_000 }] }
  await rerender({ fortune: more })
  expect(plain(document.body)).not.toMatch(/en banque/)
  await fireEvent.pointerLeave(document.documentElement)
  expect(screen.getByRole('button', { name: 'Oui, en banque' })).toBeInTheDocument()
  expect(plain(document.body)).toContain('Kamas en banque : ≈ 600 000')
  // Encore dedans : le montant suit, et une question sans objet garde sa place sans rien demander.
  await fireEvent.pointerOver(document.body)
  await rerender({ fortune: { ...more, asks: [{ ...more.asks[0], amount: 4_000_000 }] } })
  expect(plain(document.body)).toContain('4 000 000 en banque ?')
  await rerender({ fortune: { ...more, asks: [] } })
  expect(screen.getByRole('button', { name: 'Oui, en banque' })).toBeDisabled()
  // Masquée sans que la souris sorte : à son retour, plus rien n'est figé.
  shell.hidden = true
  await vi.waitFor(() => expect(screen.queryByRole('button', { name: 'Oui, en banque' })).toBeNull())
  shell.hidden = false
  await rerender({ fortune: more })
  expect(screen.getByRole('button', { name: 'Oui, en banque' })).toBeEnabled()
})
test('courbe : à l’échelle du temps, les jours sans relevé se voient', () => {
  const day = 86_400
  const at = (d: number, total: number) => ({ at: 1_798_200_000 + d * day, total, rough: false })
  const dots = place([at(0, 100), at(1, 300), at(4, 200)], 112, 62)
  expect(dots).toEqual([{ x: 6, y: 56, gap: false }, { x: 31, y: 6, gap: false }, { x: 106, y: 31, gap: true }])
  expect(place([at(0, 5)], 112, 62)).toHaveLength(1)
  expect([since(1), since(7)]).toEqual(['depuis hier', 'en 7 jours'])
})
test('les kamas se tapent encore, si on préfère ou sans écoute réseau', async () => {
  const state = listening()
  const { unmount } = render(SessionModule, { state })
  await user.click(await screen.findByRole('button', { name: 'Taper mes kamas' }))
  expect(screen.getByLabelText('Kamas au départ')).toBeInTheDocument()
  unmount()
  // Coupée depuis : les derniers montants restent visibles, mais ne servent plus à compter.
  state.settings.panels.network.enabled = false
  render(SessionModule, { state })
  expect(await screen.findByText('Tes kamas')).toBeInTheDocument()
  expect(screen.getByLabelText('Kamas au départ')).toBeInTheDocument()
})
