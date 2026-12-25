import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import DealsModule from '../lib/DealsModule.svelte'
import demo from './demo.json'

const user = userEvent.setup()
let reply: unknown
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  reply = demo.market_deals
  invoke.mockReset()
  invoke.mockImplementation((async () => reply) as never)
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
