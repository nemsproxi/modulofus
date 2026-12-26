import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import DealsModule from '../lib/DealsModule.svelte'
import type { Watched } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
let reply: unknown
let watched: Watched
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  reply = demo.market_deals
  watched = structuredClone(demo.watch_list)
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'watch_list' ? watched : reply)) as never)
})
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')

test('annonce à saisir : prix, jets, revente et gain', async () => {
  render(DealsModule, { state: sample() })
  expect(await screen.findByText(/^\+1\d \d{3}$/)).toBeInTheDocument()
  expect(plain()).toMatch(/Anneau Ouroboulos jet à \d+ %/)
  expect(plain()).toMatch(/25 Force/)
  await user.click(screen.getByRole('tab', { name: 'Lots à redécouper' }))
  expect(plain()).toMatch(/Achète 1 lot de 100 à 3 454 Revends 10 lots de 10 à 479/)
})
test('rien à saisir : le nombre d’équipements vus est donné', async () => {
  reply = { deals: [], splits: [], watched: 2 }
  render(DealsModule, { state: sample() })
  expect(await screen.findByText('Rien à saisir dans 2 équipements vus depuis 30 minutes.')).toBeInTheDocument()
})

test('objets suivis : le prix d’habitude, celui du joueur, et qui l’a vu', async () => {
  render(DealsModule, { state: sample() })
  expect(await screen.findByText('Tes objets suivis, à saisir')).toBeInTheDocument()
  expect(plain()).toMatch(/Fer ?−38 % Lot de 100 à 2 100, d'habitude 3 400 Vu par un autre joueur il y a .* : va voir/)
  expect(plain()).toMatch(/À l'unité à 29 500, d'habitude 41 000, ton prix 30 000 Vu il y a .*, regarde ses jets/)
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
  expect(await screen.findByText(/^3 objets suivis : rien sous le prix habituel/)).toBeInTheDocument()
  unmount()
  watched = { signals: [], followed: 0 }
  render(DealsModule, { state: sample() })
  expect(await screen.findByText(/^Mets l'étoile sur la fiche d'un objet/)).toBeInTheDocument()
})
