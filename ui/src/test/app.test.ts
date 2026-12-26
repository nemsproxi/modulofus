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
  await vi.waitFor(() => expect(tab('Session')).toHaveAttribute('aria-selected', 'true'), 8000)
  slow()
  await new Promise((r) => setTimeout(r, 50))
  expect(tab('Session')).toHaveAttribute('aria-selected', 'true')
}, 15_000)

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
test('le premier geste est annoncé, une seule fois', async () => {
  invoke.mockImplementation((async (c: string) => (c === 'get_state' ? sample() : undefined)) as never)
  const user = userEvent.setup()
  render(App, { label: 'notes' })
  await screen.findByRole('button', { name: 'Masquer' })
  const told = () => invoke.mock.calls.filter(([c]) => c === 'acted').length
  expect(told(), 'ouvrir la fenêtre n’est pas un geste').toBe(0)
  await user.click(document.body)
  expect(told()).toBe(1)
  await user.click(document.body)
  expect(told()).toBe(1)
})
test('une demande arrêtée par une erreur du moteur finit par être abandonnée', async () => {
  vi.useFakeTimers()
  try {
    const answers = new Map<string, (v: unknown) => void>()
    ;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke: (c: string) => new Promise((r) => answers.set(c, r)) }
    // Une autre copie, qui se croit dans Tauri.
    vi.resetModules()
    const api = await vi.importActual<typeof import('../api')>('../api')
    const lost = expect(api.backend.invoke('craft_ranking')).rejects.toMatch(/Réessaie/)
    const slow = api.backend.invoke('craft_ideas')
    api.mishap()
    const later = api.backend.invoke('craft_jobs')
    answers.get('craft_ideas')!('répondu')
    await vi.advanceTimersByTimeAsync(2100)
    await lost
    expect(await slow).toBe('répondu')
    expect(api.pending.count, 'une demande faite après l’erreur attend toujours').toBe(1)
    answers.get('craft_jobs')!('ok')
    expect(await later).toBe('ok')
    expect(api.pending.count).toBe(0)
  } finally {
    vi.useRealTimers()
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__
  }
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
test('des annonces en rafale ne font recalculer la fenêtre que deux fois, et rien tant qu’elle est repliée ou masquée', async () => {
  invoke.mockImplementation((async (c: string) => (c === 'get_state' ? sample() : undefined)) as never)
  const user = userEvent.setup()
  const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(false)
  render(App, { label: 'notes' })
  await screen.findByRole('button', { name: 'Masquer' })
  await vi.waitFor(() => expect(heard.has('workshop')).toBe(true))
  const asked = () => invoke.mock.calls.filter(([c]) => c === 'desk_get').length
  const burst = () => { for (let i = 0; i < 20; i++) heard.get('workshop')!({ payload: null }) }
  const settle = () => new Promise((r) => setTimeout(r, 450))
  await settle()
  let before = asked()
  burst()
  await turn()
  expect(asked() - before, 'le premier changement se voit tout de suite').toBe(1)
  await settle()
  expect(asked() - before, 'puis le dernier').toBe(2)
  // Le joueur est dans la fenêtre : la suite de son geste n'attend presque pas.
  await settle()
  focus.mockReturnValue(true)
  before = asked()
  burst()
  await turn()
  burst()
  await new Promise((r) => setTimeout(r, 200))
  expect(asked() - before).toBe(2)

  const state = (visible: boolean) => { const s = sample(); s.settings.panels.notes.visible = visible; return { payload: s } }
  for (const [sleep, wake] of [
    [() => user.click(screen.getByRole('button', { name: 'Replier Pense-bête' })), () => user.click(screen.getByRole('button', { name: 'Déplier Pense-bête' }))],
    [async () => heard.get('state')!(state(false)), async () => heard.get('state')!(state(true))],
  ]) {
    await sleep()
    await settle()
    before = asked()
    burst()
    await settle()
    expect(asked() - before, 'personne ne la regarde').toBe(0)
    await wake()
    await settle()
    expect(asked() - before, 'à jour dès son retour').toBe(1)
    before = asked()
    await sleep()
    await wake()
    await settle()
    expect(asked() - before, 'rien de neuf : rien à refaire').toBe(0)
  }
}, 15_000)
