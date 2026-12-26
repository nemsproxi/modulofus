import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import App from '../App.svelte'
import { backend, sample, type AppState } from '../api'
import * as views from '../lib/views'

// L'appli comme dans Tauri : le moteur annonce et répond quand il veut.
const heard = vi.hoisted(() => new Map<string, (e: { payload: unknown }) => void>())
vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), inTauri: true }))
vi.mock('@tauri-apps/api/event', () => ({ listen: async (name: string, f: never) => { heard.set(name, f); return () => {} } }))
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ listen: async () => () => {} }) }))
vi.mock('../lib/views', async (original) => ({ ...(await original<typeof import('../lib/views')>()) }))
globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} }

const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => { localStorage.clear(); heard.clear(); invoke.mockReset(); invoke.mockResolvedValue(undefined) })
const turn = () => new Promise((r) => setTimeout(r))

test("un état annoncé pendant la première réponse n'est pas remplacé par elle", async () => {
  let answer = (_: AppState) => {}
  invoke.mockImplementation(((c: string) => (c === 'get_state' ? new Promise((r) => { answer = r as never }) : Promise.resolve(undefined))) as never)
  render(App, { label: 'notes' })
  await turn()
  heard.get('state')!({ payload: { ...sample(), alarms: ['Enclos'] } })
  answer(sample())
  expect(await screen.findByText('Terminé : Enclos')).toBeInTheDocument()
  await turn()
  expect(screen.getByText('Terminé : Enclos')).toBeInTheDocument()
})

test("un refus du moteur se dit après un geste du joueur, jamais pour une mise à jour de fond", async () => {
  invoke.mockImplementation((async (c: string) => (c === 'get_state' ? sample() : undefined)) as never)
  render(App, { label: 'notes' })
  await screen.findByRole('button', { name: 'Masquer' })
  const refuse = (reason: unknown, isActive: boolean) => {
    Object.defineProperty(navigator, 'userActivation', { value: { isActive }, configurable: true })
    const event = Object.assign(new Event('unhandledrejection', { cancelable: true }), { reason })
    window.dispatchEvent(event)
    return event.defaultPrevented
  }
  expect(refuse('Atelier occupé.', false)).toBe(false)
  expect(refuse(new TypeError('panne'), true), 'une panne de la page reste une panne').toBe(false)
  await turn()
  expect(screen.queryByText(/occupé|panne/)).toBeNull()
  expect(refuse("Ce site n'est pas prévu.", true)).toBe(true)
  expect(await screen.findByText("Ce site n'est pas prévu.")).toBeInTheDocument()
})

test('le dernier onglet demandé est montré, même si un autre a mis plus de temps à se charger', async () => {
  invoke.mockImplementation((async (c: string) => (c === 'get_state' ? sample() : undefined)) as never)
  const user = userEvent.setup()
  render(App, { label: 'trades' })
  const tab = (name: string) => screen.getByRole('tab', { name })
  await screen.findByRole('tab', { name: 'Session' })
  const load = views.load
  await load('sell')
  let slow = () => {}
  vi.spyOn(views, 'load').mockImplementation(async (id) => { if (id === 'sell') await new Promise<void>((r) => { slow = r }); return load(id) })
  await user.click(tab('Prix à mettre'))
  await user.click(tab('Session'))
  await vi.waitFor(() => expect(tab('Session')).toHaveAttribute('aria-selected', 'true'))
  slow()
  await new Promise((r) => setTimeout(r, 50))
  expect(tab('Session')).toHaveAttribute('aria-selected', 'true')
})
