import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import ShareModule from '../lib/ShareModule.svelte'
import worker from '../../../server/worker.js?raw'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
let status: Record<string, unknown>
beforeEach(() => {
  status = { on: false, homes: {}, rooms: [], market: 0, error: null }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'share_status' ? status : undefined)) as never)
})
const plain = () => document.body.textContent!.replace(/\s/g, ' ')

test('chaque personnage détecté a son menu, et rien n’est partagé d’office', async () => {
  const state = sample()
  render(ShareModule, { state })
  expect(await screen.findByRole('switch', { name: "Partager les prix de l'HDV" })).toHaveAttribute('aria-checked', 'false')
  // Une fenêtre Dofus sans personnage connecté n'a pas de nom.
  const names = state.accounts.flatMap((a) => a.name || [])
  expect(screen.getAllByRole('combobox').map((c) => c.getAttribute('aria-label'))).toEqual(names.map((n) => `Serveur de ${n}`))
  await user.selectOptions(screen.getByRole('combobox', { name: `Serveur de ${names[0]}` }), 'Salar')
  expect(invoke).toHaveBeenCalledWith('share_home', { account: names[0], world: 352 })
  await user.click(screen.getByRole('switch'))
  expect(invoke).toHaveBeenCalledWith('share_set', { on: true })
})
test('un personnage enregistré reste listé quand il ne joue pas', async () => {
  status = { on: true, homes: { Machinchouette: 295 }, rooms: [{ world: 295, prices: 1204, players: 3 }], market: 295, error: 'Le serveur de prix est injoignable.' }
  render(ShareModule, { state: { ...sample(), accounts: [] } })
  expect(await screen.findByRole('combobox', { name: 'Serveur de Machinchouette' })).toHaveDisplayValue('Draconiros')
  expect(plain()).toContain('1 204 prix de 3 joueurs')
  expect(plain()).toContain('les prix de Draconiros')
  expect(screen.getByRole('alert')).toHaveTextContent('injoignable')
})
test('partage actif sans aucun serveur choisi : il le dit', async () => {
  status = { ...status, on: true }
  render(ShareModule, { state: sample() })
  expect(await screen.findByText(/Choisis le serveur d'au moins un personnage/)).toBeInTheDocument()
})
test('les mêmes serveurs de jeu que le serveur de partage', async () => {
  render(ShareModule, { state: sample() })
  const [list] = await screen.findAllByRole('combobox')
  const known = JSON.parse(/const WORLDS = (\[.*?\])/.exec(worker)![1]) as number[]
  const shown = [...list.querySelectorAll('option')].map((o) => Number(o.value)).filter(Boolean)
  expect(shown.sort((a, b) => a - b)).toEqual(known)
})
