import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample, type AppState } from '../api'
import Launcher from '../lib/Launcher.svelte'
import { run, show, todo } from '../lib/todo'
import type { Step } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
let replies: Record<string, unknown>
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  replies = structuredClone(demo) as Record<string, unknown>
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => replies[c]) as never)
  localStorage.clear()
  // 25 décembre 2026, 13 h à Paris.
  vi.spyOn(Date, 'now').mockReturnValue(demo.now * 1000)
})
const open = async (change: (s: AppState) => void = () => {}) => {
  const state = sample()
  change(state)
  render(Launcher, { state })
  await user.click(screen.getByRole('button', { name: 'Que faire maintenant' }))
}

test('cinq lignes au plus, une action chacune', async () => {
  await open()
  const lines = await vi.waitFor(() => { const all = document.querySelectorAll('.page .hit'); expect(all).toHaveLength(5); return [...all].map((l) => l.textContent!.replace(/\s+/g, ' ').trim()) })
  expect(lines[0]).toMatch(/^Écailles d'Ouroboulos ?1 lot à remettre en vente ?79 380$/)
  expect(lines[1]).toMatch(/^Anneau Ouroboulos ?×2 ?Fabrique, tu as tout ?\+30 340$/)
  expect(lines[4]).toMatch(/^Fer et 1 autre ?3 lots dépassés ?9 019$/)
  // Chaque ligne a la couleur du module où elle mène.
  expect([...document.querySelectorAll<HTMLElement>('.step')].map((s) => s.dataset.group)).toEqual(['kamas', 'kamas', 'aventure', 'kamas', 'kamas'])
  expect(document.querySelectorAll('.step .sign svg')).toHaveLength(5)
  await user.click(screen.getByRole('button', { name: /^Fer et 1 autre/ }))
  expect(invoke).toHaveBeenLastCalledWith('open_on', { id: 'sell', target: '' })
  await user.click(screen.getByRole('button', { name: /^Anneau Ouroboulos/ }))
  expect(invoke).toHaveBeenLastCalledWith('open_on', { id: 'craft', target: '18424' })
})
test('vendre au plus haut lance la tournée par cet objet, même s’il est en banque', async () => {
  localStorage.setItem('gardes', '[7]')
  const copper = demo.todo_get.find((s) => s.kind === 'sell')!.item
  invoke.mockImplementation((async (c: string) => { if (c === 'round_sell') throw 'Rien à vendre'; return replies[c] }) as never)
  await open()
  await user.click(await screen.findByRole('button', { name: /^Cuivre ?×600.*Vends, \+43 %/ }))
  expect(invoke).toHaveBeenCalledWith('round_sell', { kept: [7], offering: null, first: copper.id })
  expect(invoke).toHaveBeenLastCalledWith('open_on', { id: 'stock', target: '' })
})
test('offrande du jour : comptée pour ceux qui ne l’ont pas faite', async () => {
  const state = sample()
  await todo(state)
  expect(invoke).toHaveBeenLastCalledWith('todo_get', { kept: [], offering: null })
  state.settings.panels.almanax.enabled = true
  const { almanaxDay } = await import('../lib/almanax')
  const today = almanaxDay(new Date())
  replies.desk_get = { ...demo.desk_get, captures: {}, almanax: { day: today, done: ['Kiwi-Bleu'], away: [] } }
  await todo(state)
  expect(invoke).toHaveBeenLastCalledWith('todo_get', { kept: [], offering: expect.objectContaining({ heads: 1 }) })
  replies.desk_get = { ...demo.desk_get, captures: {}, almanax: { day: today, done: ['Kiwi-Bleu', 'Prune'], away: [] } }
  await todo(state)
  expect(invoke).toHaveBeenLastCalledWith('todo_get', { kept: [], offering: null })
})
test('sans bénéfice connu, pas de chiffre ; rien à faire, c’est dit', async () => {
  const gift = demo.todo_get.find((s) => s.kind === 'almanax') as Step
  expect(show({ ...gift, value: null }).value).toBe('')
  expect(show({ ...gift, kind: 'buy', swing: -38 }).line).toBe('Achète, −38 %')
  await run({ ...gift, kind: 'buy' }, sample())
  expect(invoke, 'la liste où il est').toHaveBeenLastCalledWith('open_on', { id: 'deals', target: String(gift.item.id) })
  replies.todo_get = []
  await open()
  expect(await screen.findByText("Rien d'urgent")).toBeInTheDocument()
})
test('un refus du moteur se dit, sans faire croire que rien n’est à faire', async () => {
  invoke.mockImplementation((async (c: string) => { if (c === 'todo_get') throw 'Atelier occupé.'; return replies[c] }) as never)
  await open()
  expect(await screen.findByRole('alert')).toHaveTextContent('Atelier occupé.')
  expect(screen.queryByText("Rien d'urgent")).toBeNull()
})
test('le jeu prévient sans arrêt : le classement n’est relu que toutes les cinq secondes', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'performance'] })
  // Dix annonces par seconde.
  const every = setInterval
  const often = vi.spyOn(globalThis, 'setInterval').mockImplementation(((f: () => void) => every(f, 100)) as never)
  const TodoList = (await import('../lib/TodoList.svelte')).default
  const { unmount } = render(TodoList, { state: sample() })
  const asked = () => invoke.mock.calls.filter(([c]) => c === 'todo_get').length
  await vi.advanceTimersByTimeAsync(10)
  expect(asked()).toBe(1)
  await vi.advanceTimersByTimeAsync(4900)
  expect(asked()).toBe(1)
  await vi.advanceTimersByTimeAsync(5200)
  expect(asked()).toBe(3)
  unmount()
  often.mockRestore()
  vi.useRealTimers()
})
