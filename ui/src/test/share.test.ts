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
  status = { on: false, world: 0, prices: 0, players: 0, error: null }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'share_status' ? status : undefined)) as never)
})
test('rien n’est partagé d’office : le joueur choisit son serveur, puis active', async () => {
  render(ShareModule, { state: sample() })
  expect(await screen.findByRole('switch', { name: "Partager les prix de l'HDV" })).toHaveAttribute('aria-checked', 'false')
  await user.selectOptions(screen.getByRole('combobox', { name: 'Serveur de jeu' }), 'Imagiro')
  // Rien n'est retenu avant sa confirmation, et « Non » revient en arrière.
  expect(screen.getByText('Tu joues bien sur Imagiro ?')).toBeInTheDocument()
  expect(invoke).not.toHaveBeenCalledWith('share_set', expect.anything())
  await user.click(screen.getByRole('button', { name: 'Non' }))
  expect(screen.getByRole('combobox')).toHaveValue('0')
  expect(invoke).not.toHaveBeenCalledWith('share_set', expect.anything())
  await user.selectOptions(screen.getByRole('combobox'), 'Dakal')
  await user.click(screen.getByRole('button', { name: 'Oui, je joue sur Dakal' }))
  expect(invoke).toHaveBeenCalledWith('share_set', { on: false, world: 353 })
})
test('sans serveur validé, le partage ne s’active pas', async () => {
  render(ShareModule, { state: sample() })
  await user.click(await screen.findByRole('switch'))
  expect(invoke).not.toHaveBeenCalledWith('share_set', expect.anything())
  expect(screen.getByText('Choisis et valide ton serveur de jeu pour commencer.')).toBeInTheDocument()
})
test('changer de serveur se confirme aussi, partage actif', async () => {
  status = { on: true, world: 291, prices: 5, players: 1, error: null }
  render(ShareModule, { state: sample() })
  await user.selectOptions(await screen.findByRole('combobox'), 'Dakal')
  expect(screen.getByText(/prix reçus d'Imagiro seront oubliés/)).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Oui, je joue sur Dakal' }))
  expect(invoke).toHaveBeenCalledWith('share_set', { on: true, world: 353 })
})
test('prix reçus et panne du serveur', async () => {
  status = { on: true, world: 291, prices: 1204, players: 3, error: 'Le serveur de prix est injoignable.' }
  render(ShareModule, { state: sample() })
  expect((await screen.findByText(/reçus de 3 joueurs/)).textContent!.replace(/\s/g, ' ')).toContain('1 204 prix')
  expect(screen.getByRole('alert')).toHaveTextContent('injoignable')
})
test('les mêmes serveurs de jeu que le serveur de partage', async () => {
  render(ShareModule, { state: sample() })
  await screen.findByRole('switch')
  const known = JSON.parse(/const WORLDS = (\[.*?\])/.exec(worker)![1]) as number[]
  const shown = [...screen.getByRole('combobox').querySelectorAll('option')].map((o) => Number(o.value)).filter(Boolean)
  expect(shown.sort((a, b) => a - b)).toEqual(known)
})
