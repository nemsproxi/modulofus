import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import IdeasModule from '../lib/IdeasModule.svelte'
import ModuleView from '../lib/ModuleView.svelte'
import demo from './demo.json'

const user = userEvent.setup()
let replies: Record<string, unknown>
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  localStorage.clear()
  replies = structuredClone(demo) as Record<string, unknown>
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => replies[c]) as never)
  // Un relevé d'exemple ne doit pas vieillir avec le calendrier.
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
})
const idea = demo.craft_ideas.find((i) => i.item.name === 'Anneau Ouroboulos')!
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')

test('une idée : gain, dépense, fiche et courses', async () => {
  render(IdeasModule, { state: sample() })
  const line = await screen.findByRole('button', { name: /^Anneau Ouroboulos/ })
  expect(line.textContent!.replace(/\s+/g, ' ')).toMatch(/Brise 52 240 pour 19 860 ?\+28 280/)
  expect(screen.queryByText('Métier'), 'le reste attend un clic').toBeNull()
  await user.click(line)
  expect(plain(), 'l’âge du coefficient').toMatch(/MétierBijoutier niv. 80 ?Coefficient213 % il y a /)
  await user.click(screen.getByRole('button', { name: 'Voir la fiche' }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: idea.outlet === 'crush' ? 'crush' : 'craft', target: String(idea.item.id) })
  await user.click(screen.getByRole('button', { name: 'Ajouter aux courses : Anneau Ouroboulos' }))
  expect(invoke).toHaveBeenCalledWith('craft_add_basket', { items: [[idea.item.id, 1]] })
})
test('une seule ligne ouverte à la fois, et l’aide derrière le « ? »', async () => {
  render(IdeasModule, { state: sample() })
  const [first, second] = await screen.findAllByRole('button', { name: /(Ouroboulos|Fascine)/ })
  await user.click(first)
  await user.click(second)
  expect([first, second].map((b) => b.getAttribute('aria-expanded'))).toEqual(['false', 'true'])
  expect(screen.getAllByRole('button', { name: 'Voir la fiche' })).toHaveLength(1)
  expect(screen.queryByRole('note')).toBeNull()
  screen.getByRole('button', { name: 'Aide' }).focus()
  await user.keyboard('{Enter}')
  expect(screen.getByRole('note')).toHaveTextContent(/après taxe.*≈ : prix moyen/)
})
test('un coefficient de plus d’un jour se voit sans ouvrir la ligne', async () => {
  replies.craft_ideas = [{ ...idea, coef: { value: 212.5, at: Date.now() / 1000 - 2 * 86_400 } }]
  render(IdeasModule, { state: sample() })
  expect(await screen.findByText('à vérifier')).toBeInTheDocument()
})
test('les filtres sont envoyés et retenus', async () => {
  const { unmount } = render(IdeasModule, { state: sample() })
  await user.click(screen.getByRole('checkbox', { name: 'Faisable avec mon stock' }))
  await user.type(screen.getByLabelText('Dépense maximale par objet'), '50k{Enter}')
  const filter = { sort: 'profit', ready: true, budget: 50_000, real: false }
  expect(invoke).toHaveBeenLastCalledWith('craft_ideas', { filter })
  unmount()
  invoke.mockClear()
  render(IdeasModule, { state: sample() })
  expect(invoke).toHaveBeenCalledWith('craft_ideas', { filter })
})
test('ce qui part d’abord : l’ordre est demandé au moteur, et le manque de ventes est dit', async () => {
  const slow = { lot: 1, sold: 0, unsold: 2, waiting: 1, half: null, verdict: 'slow' }
  replies.craft_ideas = demo.craft_ideas.map((i) => ({ ...i, demand: i === idea ? { ...slow, verdict: 'unsure' } : null }))
  render(IdeasModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Anneau Ouroboulos/ }))
  expect(plain()).not.toMatch(/invendu|part mal|Pas assez de ventes/)
  await user.click(screen.getByRole('radio', { name: 'Ce qui part' }))
  expect(invoke).toHaveBeenLastCalledWith('craft_ideas', { filter: { sort: 'selling', ready: false, budget: null, real: false } })
  expect(plain()).toContain('Pas assez de ventes : trié par bénéfice')
  replies.craft_ideas = [{ ...idea, demand: slow }]
  await user.click(screen.getByRole('radio', { name: 'Bénéfice' }))
  expect(await screen.findByText('part mal')).toBeInTheDocument()
  expect(await screen.findByText('Se vend mal : aucun vendu, 3 invendus')).toBeInTheDocument()
})
test('aucune idée : la raison dépend des filtres', async () => {
  replies.craft_ideas = []
  render(IdeasModule, { state: sample() })
  expect(await screen.findByText(/Pas encore assez de prix/)).toBeInTheDocument()
  await user.click(screen.getByRole('checkbox', { name: 'Prix HDV vus seulement' }))
  expect(await screen.findByText('Rien avec ces filtres')).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Retirer les filtres' }))
  expect(await screen.findByText(/Pas encore assez de prix/)).toBeInTheDocument()
  expect(screen.getByRole('checkbox', { name: 'Prix HDV vus seulement' })).not.toBeChecked()
})
test('fournée du jour : le gain d’abord, le détail d’un clic, ses courses lancées d’un autre', async () => {
  render(IdeasModule, { state: sample() })
  const open = await screen.findByRole('button', { name: /^Fournée du jour ?\+43\s318$/ })
  expect(screen.queryByText('Dépense')).toBeNull()
  await user.click(open)
  expect(screen.queryByRole('radio', { name: 'Rentabilité' }), 'elle prend la place des idées').toBeNull()
  const panel = screen.getByRole('region', { name: 'Fournée du jour' }).textContent!.replace(/\s+/g, ' ')
  expect(panel).toMatch(/Anneau Ouroboulos ?×1 ?Bijoutier niv. 80 ?\+31 059.*Substrat de Fascine ?×10.*Dépense ?33 610/)
  await user.click(screen.getByRole('button', { name: 'Faire les courses' }))
  expect(invoke).toHaveBeenCalledWith('craft_add_basket', { items: demo.craft_batch.picks.map((p) => [p.item.id, p.quantity]) })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: 'shopping' }))
  const order = invoke.mock.calls.map(([c]) => c)
  expect(order.indexOf('round_buy'), 'la tournée part avec toute la liste').toBeGreaterThan(order.indexOf('craft_add_basket'))
})
test('fournée : tout est déjà là, il ne reste qu’à fabriquer', async () => {
  replies.craft_batch = { ...demo.craft_batch, outlay: 0 }
  render(IdeasModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Fournée du jour/ }))
  await user.click(screen.getByRole('button', { name: 'Fabriquer' }))
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: 'shopping' }))
  expect(invoke, 'aucune tournée vide').not.toHaveBeenCalledWith('round_buy')
})
test('fournée : une vente en cours n’est pas remplacée, une tournée de courses reprend avec tout', async () => {
  replies.round_get = demo.round_sale
  const { unmount } = render(IdeasModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Fournée du jour/ }))
  await user.click(await screen.findByRole('button', { name: 'Mettre aux courses' }))
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: 'shopping' }))
  expect(invoke).not.toHaveBeenCalledWith('round_buy')
  unmount()
  replies.round_get = demo.round
  render(IdeasModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Fournée du jour/ }))
  await user.click(await screen.findByRole('button', { name: 'Faire les courses' }))
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('round_buy'))
})
test('la fournée est demandée en même temps que les idées : elle ne les pousse pas ensuite', async () => {
  replies.craft_ideas = []
  render(IdeasModule, { state: sample() })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('craft_batch', expect.anything()))
  expect(await screen.findByText(/Pas encore assez de prix/)).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: /Fournée/ }), 'rien à préparer sans idée').toBeNull()
})
test('ouverte par la recherche : la fournée tout de suite, ou les idées s’il n’y en a pas', async () => {
  replies.take_target = 'batch'
  const { unmount } = render(ModuleView, { id: 'ideas', state: sample() })
  expect(await screen.findByRole('region', { name: 'Fournée du jour' })).toBeInTheDocument()
  unmount()
  replies.craft_batch = { picks: [], outlay: 0, profit: 0 }
  render(ModuleView, { id: 'ideas', state: sample() })
  await screen.findByRole('button', { name: /^Fournée du jour/ })
  expect(await screen.findByRole('radio', { name: 'Bénéfice' })).toBeInTheDocument()
})
test('fournée sans prix sûrs : ils se revoient d’un clic', async () => {
  replies.craft_batch = { picks: [], outlay: 0, profit: 0, lack: 'prices' }
  render(IdeasModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Fournée du jour ?Revoir les prix/ }))
  expect(invoke).toHaveBeenCalledWith('round_check')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: 'review' }))
})
test('fournée : un double clic ne la met aux courses qu’une fois', async () => {
  render(IdeasModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: /^Fournée du jour/ }))
  invoke.mockImplementation((async (c: string) => { await new Promise((r) => setTimeout(r, 30)); return replies[c] }) as never)
  await user.dblClick(screen.getByRole('button', { name: 'Faire les courses' }))
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: 'shopping' }))
  expect(invoke.mock.calls.filter(([c]) => c === 'craft_add_basket')).toHaveLength(1)
})
test('prix à revoir, mais personne n’en vend : c’est dit', async () => {
  replies.craft_batch = { picks: [], outlay: 0, profit: 0, lack: 'prices' }
  render(IdeasModule, { state: sample() })
  await screen.findByRole('button', { name: /^Fournée du jour/ })
  invoke.mockImplementation((async (c: string) => { if (c === 'round_check') throw 'Aucun prix à revoir.'; return replies[c] }) as never)
  await user.click(screen.getByRole('button', { name: /^Fournée du jour/ }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Tout est vu, mais personne n\'en vend pour l\'instant')
})
test('fournée vide pour une autre raison : elle est dite, sans prix à revoir', async () => {
  replies.craft_batch = { picks: [], outlay: 0, profit: 0, lack: 'kamas' }
  render(IdeasModule, { state: sample() })
  expect(await screen.findByText('Fournée du jour : pas assez de kamas')).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: /Revoir les prix/ })).toBeNull()
})
test('la fournée garde ce qu’il faut pour l’offrande du jour', async () => {
  const state = sample()
  state.settings.panels.almanax.enabled = true
  render(IdeasModule, { state })
  await screen.findByRole('button', { name: /^Fournée du jour/ })
  expect(invoke).toHaveBeenCalledWith('craft_batch', { offering: expect.objectContaining({ item: expect.any(Number), quantity: expect.any(Number), heads: expect.any(Number) }) })
})
