import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import App from '../App.svelte'
import { backend, pending, sample, type AppState } from '../api'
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

test("la fenêtre garde sa hauteur d'avant jusqu'aux premières réponses, puis suit son contenu", async () => {
  localStorage.setItem('haut-notes', '431')
  invoke.mockImplementation((async (c: string) => (c === 'get_state' ? sample() : undefined)) as never)
  pending.count = 1
  const { container } = render(App, { label: 'notes' })
  await screen.findByRole('button', { name: 'Masquer' })
  const page = container.querySelector<HTMLElement>('.root')!
  expect(page.style.minHeight).toBe('431px')
  page.getBoundingClientRect = () => ({ height: 520 }) as DOMRect
  await new Promise((r) => setTimeout(r, 60))
  expect(page.style.minHeight, 'encore une réponse à venir').toBe('431px')
  pending.count = 0
  await vi.waitFor(() => expect(page.style.minHeight).toBe(''))
  expect(localStorage.getItem('haut-notes'), 'retenue pour la prochaine fois').toBe('520')
})
test('un moteur lent se voit, pareil partout, sans clignoter pour une réponse rapide', async () => {
  invoke.mockImplementation((async (c: string) => (c === 'get_state' ? sample() : undefined)) as never)
  render(App, { label: 'notes' })
  await screen.findByRole('button', { name: 'Masquer' })
  const busy = (n: number) => { pending.count = n; pending.changed() }
  busy(1)
  await new Promise((r) => setTimeout(r, 100))
  busy(0)
  await new Promise((r) => setTimeout(r, 300))
  expect(screen.queryByRole('progressbar')).toBeNull()
  busy(1)
  expect(await screen.findByRole('progressbar', { name: 'Chargement' })).toBeInTheDocument()
  busy(0)
  await vi.waitFor(() => expect(screen.queryByRole('progressbar')).toBeNull())
})
test('les flèches passent d’un onglet à l’autre', async () => {
  invoke.mockImplementation((async (c: string) => (c === 'get_state' ? sample() : undefined)) as never)
  const user = userEvent.setup()
  render(App, { label: 'trades' })
  ;(await screen.findByRole('tab', { name: 'Achats & ventes' })).focus()
  await user.keyboard('{ArrowLeft}')
  await vi.waitFor(() => expect(screen.getByRole('tab', { name: 'Session' })).toHaveAttribute('aria-selected', 'true'))
  await vi.waitFor(() => expect(screen.getByRole('tab', { name: 'Session' })).toHaveFocus())
})
