import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample, type AppState } from '../api'
import Launcher from '../lib/Launcher.svelte'
import { isNew } from '../lib/welcome'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  localStorage.clear()
  invoke.mockReset()
  invoke.mockResolvedValue(undefined as never)
})
/** Comme à l'installation : deux modules actifs, un raccourci pour la recherche, aucune fenêtre choisie. */
const fresh = (change: (s: AppState) => void = () => {}) => {
  const s = sample()
  s.accounts = []
  s.choosing = true
  s.settings.bindings.push([{ key: { vk: 70, ctrl: true, alt: false, shift: true } }, 'search'])
  change(s)
  return s
}
const press = (name: string | RegExp) => user.click(screen.getByRole('button', { name }))
const enabled = () => invoke.mock.calls.filter(([c]) => c === 'set_enabled').map(([, a]) => a)

test('seulement pour un nouveau', () => {
  expect(isNew(fresh())).toBe(true)
  expect(isNew(fresh((s) => { s.settings.panels.craft.enabled = true })), 'il a déjà choisi').toBe(false)
  expect(isNew(fresh((s) => { s.settings.remembered = ['Kiwi-Bleu'] })), 'il a déjà joué avec').toBe(false)
  expect(isNew(fresh((s) => { s.whatsNew = '- Mieux' })), 'il vient de mettre à jour').toBe(false)
  localStorage.setItem('accueil', '1')
  expect(isNew(fresh())).toBe(false)
})
test('trois écrans : outils, écoute avec son risque, raccourci, puis ses personnages', async () => {
  const { rerender, unmount } = render(Launcher, { state: fresh() })
  expect(screen.getByRole('img', { name: 'Étape 1 sur 3' })).toBeInTheDocument()
  expect(invoke, 'une seule fenêtre à regarder').toHaveBeenCalledWith('hide_panel', { id: 'windows' })
  expect(screen.getAllByRole('switch').filter((s) => s.getAttribute('aria-checked') === 'true').map((s) => s.textContent!.trim())).toEqual(['Prix & craft', 'Ventes', 'Recherche', 'Fenêtres & souris'])
  await user.click(screen.getByRole('switch', { name: 'Donjons' }))
  await user.click(screen.getByRole('switch', { name: 'Recherche' }))
  expect(enabled(), 'rien ne s’ouvre pendant le choix').toEqual([])
  await press('Continuer')
  expect(enabled()).toEqual([{ id: 'craft', on: true }, { id: 'trades', on: true }, { id: 'dungeons', on: true }])
  expect(invoke, 'dans la barre, sans couvrir le jeu').toHaveBeenCalledWith('hide_panel', { id: 'dungeons' })
  expect(await screen.findByText('Ankama peut y voir une infraction')).toBeInTheDocument()
  await press('Activer')
  expect(invoke).toHaveBeenCalledWith('set_enabled', { id: 'network', on: true })
  await rerender({ state: fresh((s) => { s.settings.panels.network.enabled = true }) })
  expect(await screen.findByText('Activé')).toBeInTheDocument()
  await press('Continuer')
  invoke.mockImplementation((async (c: string) => (c === 'capture_trigger' ? { key: { vk: 113, ctrl: false, alt: false, shift: false } } : undefined)) as never)
  await press(/Ctrl \+ Maj \+ F/)
  expect(invoke).toHaveBeenCalledWith('set_binding', { action: 'search', trigger: { key: { vk: 113, ctrl: false, alt: false, shift: false } } })
  await press("C'est parti")
  expect(invoke).toHaveBeenCalledWith('show_panel', { id: 'craft' })
  expect(await screen.findByText('Quelles fenêtres sont tes personnages ?')).toBeInTheDocument()
  unmount()
  render(Launcher, { state: fresh() })
  expect(screen.queryByText('Choisis tes outils'), 'une seule fois').toBeNull()
})
test('sans l’écoute, rien n’est activé', async () => {
  render(Launcher, { state: fresh() })
  await press('Continuer')
  expect(await screen.findByText(/^Sans elle : prix lus à l'écran/)).toBeInTheDocument()
  await user.click(await screen.findByRole('button', { name: 'Non merci' }))
  expect(enabled()).not.toContainEqual({ id: 'network', on: true })
  expect(await screen.findByText("Tout se cherche d'un raccourci")).toBeInTheDocument()
})
test('passer : les outils de base dans la barre, et c’est fini', async () => {
  render(Launcher, { state: fresh() })
  await press('Passer')
  expect(enabled()).toEqual([{ id: 'craft', on: true }, { id: 'trades', on: true }, { id: 'search', on: true }])
  expect(await screen.findByText('Quelles fenêtres sont tes personnages ?')).toBeInTheDocument()
  expect(localStorage.getItem('accueil')).toBe('1')
})
test('refermer vaut passer : le moteur n’attend plus', async () => {
  render(Launcher, { state: fresh() })
  await user.keyboard('{Escape}')
  expect(invoke).toHaveBeenCalledWith('skip_choice')
  expect(screen.queryByText('Choisis tes outils')).toBeNull()
})
