import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import DealsModule from '../lib/DealsModule.svelte'
import ModuleView from '../lib/ModuleView.svelte'
import type { Move, Watched } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
let reply: unknown
let watched: Watched
let moves: Move[]
let target: string | null
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  reply = demo.market_deals
  watched = structuredClone(demo.watch_list)
  moves = []
  target = null
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'watch_list' ? watched : c === 'price_moves' ? moves : c === 'take_target' ? target : reply)) as never)
})
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')

test('annonce à saisir : prix, jets, revente et gain', async () => {
  render(DealsModule, { state: sample() })
  await user.click(await screen.findByRole('tab', { name: /^Équipements/ }))
  expect(await screen.findByText(/^\+1\d \d{3}$/)).toBeInTheDocument()
  expect(plain(), 'le risque reste sous les yeux').toContain("Regarde les malus avant d'acheter")
  await user.click(screen.getByRole('button', { name: /Anneau Ouroboulos.*29.500 → 40.669/ }))
  expect(plain()).toMatch(/Achète29 500 ?Revends40 669 ?Jet\d+ %/)
  expect(plain()).toMatch(/25 Force/)
  await user.click(screen.getByRole('tab', { name: /^Lots/ }))
  await user.click(screen.getByRole('button', { name: /Fer.*Lot de 100 → lots de 10/ }))
  expect(plain()).toMatch(/Achète1 lot de 100 à 3 454 ?Revends10 lots de 10 à 479/)
})
test('rien à saisir : le nombre d’équipements vus est donné', async () => {
  reply = { deals: [], splits: [], watched: 2 }
  watched = { signals: [], followed: 0 }
  render(DealsModule, { state: sample() })
  expect(await screen.findByText('Rien à saisir sur 2 vus')).toBeInTheDocument()
})

test('objets suivis : le prix d’habitude, celui du joueur, et qui l’a vu', async () => {
  render(DealsModule, { state: sample() })
  await vi.waitFor(() => expect(screen.getByRole('tab', { name: /^Suivis/ })).toHaveAttribute('aria-selected', 'true'))
  // Sans ouvrir : le prix, et ce dont il faut se méfier.
  expect(plain()).toMatch(/Fer ?×100 ?2 100, vu par un autre ?−38 %/)
  expect(plain()).toMatch(/Anneau Ouroboulos ?29 500, regarde ses jets/)
  await user.click(screen.getByRole('button', { name: /^Fer/ }))
  expect(plain()).toMatch(/D'habitude3 400 ?Vuil y a .*, par un autre joueur/)
  await user.click(screen.getByRole('button', { name: /29.500, regarde/ }))
  expect(plain()).toMatch(/D'habitude41 000 ?Ton prix30 000/)
})
test('une fenêtre cachée ne marque pas les offres comme vues', async () => {
  const state = sample()
  state.settings.panels.deals.visible = false
  const { rerender } = render(DealsModule, { state })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('watch_list', { shown: false }))
  expect(invoke).not.toHaveBeenCalledWith('watch_list', { shown: true })
  await rerender({ state: sample() })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('watch_list', { shown: true }))
})
test('rien à bon prix : il dit ce qui est suivi, ou comment suivre', async () => {
  watched = { signals: [], followed: 3 }
  const { unmount } = render(DealsModule, { state: sample() })
  await user.click(await screen.findByRole('tab', { name: 'Suivis' }))
  expect(await screen.findByText(/^3 suivis, rien à saisir/)).toBeInTheDocument()
  unmount()
  watched = { signals: [], followed: 0 }
  render(DealsModule, { state: sample() })
  await user.click(screen.getByRole('button', { name: 'Aide' }))
  expect(screen.getByRole('note')).toHaveTextContent("L'étoile d'une fiche fait suivre l'objet ici")
})

const chosen = () => document.querySelector('.tabs [aria-selected=true]')?.textContent!.replace(/\s+/g, ' ')
test('une liste à la fois : la première qui a quelque chose, et elle ne change plus toute seule', async () => {
  watched = { signals: [], followed: 2 }
  moves = structuredClone(demo.price_moves) as Move[]
  const { rerender } = render(DealsModule, { state: sample() })
  await vi.waitFor(() => expect(chosen()).toBe('Ça bouge 2'))
  expect(invoke, 'rien de suivi n’est encore montré').not.toHaveBeenCalledWith('watch_list', { shown: true })
  watched = structuredClone(demo.watch_list)
  const folded = sample()
  folded.settings.panels.deals.visible = false
  await rerender({ state: folded })
  await rerender({ state: sample() })
  expect(chosen()).toBe('Ça bouge 2')
})
test('un objet demandé ouvre la liste où il est', async () => {
  moves = structuredClone(demo.price_moves) as Move[]
  target = String(moves[1].item.id)
  render(ModuleView, { id: 'deals', state: sample() })
  await vi.waitFor(() => expect(chosen()).toBe('Ça bouge 2'))
})
