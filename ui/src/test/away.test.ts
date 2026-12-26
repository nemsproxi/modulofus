import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend } from '../api'
import AwayList from '../lib/AwayList.svelte'
import type { AwayView } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
let view: AwayView
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  view = structuredClone(demo.away_get)
  invoke.mockReset()
  invoke.mockImplementation((async (c: string, a?: Record<string, unknown>) => {
    if (c === 'away_read') view.list = view.list.filter((b) => b.name !== a!.name)
    return c === 'away_get' ? structuredClone(view) : undefined
  }) as never)
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
})
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')

test('un bilan par personnage, avec ce qui est déduit', async () => {
  render(AwayList)
  expect(await screen.findByRole('button', { name: /Prune.*4 lots partis, 1 revenu.*≈ 51.700/ })).toBeInTheDocument()
  expect(screen.getByRole('button', { name: /Kiwi-Bleu.*1 lot vendu.*3.900/ })).toBeInTheDocument()
  expect(plain(), 'le total des deux').toMatch(/^ ?Pendant ton absence ?≈ 55 600/)
  expect(plain(), 'sûr : pas de ≈').not.toContain('≈ 3 900')
  expect(invoke).not.toHaveBeenCalledWith('away_read', expect.anything())
})
test('ouvert, il reste sous les yeux ; refermé, il a disparu', async () => {
  render(AwayList)
  await user.click(await screen.findByRole('button', { name: /^Kiwi-Bleu/ }))
  expect(invoke).toHaveBeenCalledWith('away_read', { name: 'Kiwi-Bleu', until: demo.away_get.list[1].until })
  await vi.waitFor(() => expect(plain()).toMatch(/Prune.*Kiwi-Bleu.*Dernière fois il y a 9 h.*Substrat de Fascine/))
  await user.click(screen.getByRole('button', { name: /^Kiwi-Bleu/ }))
  expect(screen.queryByRole('button', { name: /^Kiwi-Bleu/ })).toBeNull()
  expect(screen.getByRole('button', { name: /^Prune/ })).toBeInTheDocument()
})
test('un lot repris par le joueur sort du total', async () => {
  render(AwayList)
  await user.click(await screen.findByRole('button', { name: /^Prune/ }))
  expect(plain()).toMatch(/Écailles d'Ouroboulos ?×10 ?revenu/)
  await user.click(screen.getByRole('button', { name: "Je l'avais repris : Fer" }))
  expect(invoke).toHaveBeenCalledWith('trades_change', { change: { notSold: demo.away_get.list[0].lots[1].ids[0] } })
  expect(await screen.findByRole('button', { name: /Prune.*3 lots partis, 1 revenu.*≈ 48.300/ })).toBeInTheDocument()
})
test('rien de nouveau : rien à l’écran', async () => {
  view.list = []
  render(AwayList)
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('away_get'))
  expect(plain().trim()).toBe('')
})
