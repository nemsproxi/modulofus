import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import DealsModule from '../lib/DealsModule.svelte'
import MovesList from '../lib/MovesList.svelte'
import type { Move } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
let list: Move[]
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  list = structuredClone(demo.price_moves)
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'price_moves' ? list : c === 'market_deals' ? demo.market_deals : undefined)) as never)
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
})
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')

test('prix qui bougent : quoi vendre, quoi stocker, et de combien', async () => {
  render(DealsModule, { state: sample() })
  expect(await screen.findByRole('button', { name: /^Écailles d'Ouroboulos.*Vends, 10.900 les 10 ?\+38 %/ })).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: /^Carapace du Mantiscore.*Stocke, 1.600.*−30 %/ }))
  expect(plain()).toMatch(/D'habitude2 300 ?Il en manque10 ?Vuil y a 5 min/)
})
test('un prix moyen du jeu le dit', async () => {
  list = [{ ...list[0], lot: 0, price: 56, usual: 40 }]
  render(MovesList, { state: sample(), visible: true })
  expect(await screen.findByRole('button', { name: /Vends, ≈ 56 l'unité.*\+40 %/ })).toBeInTheDocument()
})
test('fenêtre cachée : pas vue, objets gardés écartés, et rien ne s’affiche sans mouvement', async () => {
  list = []
  localStorage.setItem('gardes', '[312]')
  render(MovesList, { state: sample(), visible: false })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('price_moves', { kept: [312], offering: null, shown: false }))
  expect(invoke).not.toHaveBeenCalledWith('price_moves', { kept: [312], offering: null, shown: true })
  expect(screen.queryByRole('button')).toBeNull()
})
