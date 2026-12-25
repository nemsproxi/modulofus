import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import NetworkModule from '../lib/NetworkModule.svelte'
import type { NetStatus } from '../workshop'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const now = 1_798_200_000
const off: NetStatus = { phase: 'off', error: null, traffic: false, kamas: {}, stock: 0, averages: 0, recent: [] }
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')
function show(status: Partial<NetStatus>) {
  vi.spyOn(Date, 'now').mockReturnValue(now * 1000)
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'net_status' ? { ...off, ...status } : undefined)) as never)
  return render(NetworkModule, { state: sample() })
}
beforeEach(() => invoke.mockReset())

test('sans Npcap : un bouton l’installe, et la page officielle reste possible en cas d’échec', async () => {
  show({ phase: 'missing' })
  await user.click(await screen.findByRole('button', { name: 'Installer Npcap' }))
  expect(invoke).toHaveBeenCalledWith('net_install')
  expect(screen.queryByRole('button', { name: 'Ouvrir la page de Npcap' })).toBeNull()
  invoke.mockImplementation((async (c: string) => { if (c === 'net_install') throw 'Téléchargement impossible.' }) as never)
  await user.click(screen.getByRole('button', { name: 'Installer Npcap' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Téléchargement impossible.')
  await user.click(screen.getByRole('button', { name: 'Ouvrir la page de Npcap' }))
  expect(invoke).toHaveBeenCalledWith('open_site', { url: 'https://npcap.com/#download' })
})
test('écoute sans Dofus, puis avec', async () => {
  const { unmount } = show({ phase: 'listening' })
  expect(await screen.findByText(/En attente de Dofus/)).toBeInTheDocument()
  unmount()
  show({
    phase: 'listening', traffic: true, kamas: { 'Kiwi-Bleu': 1_234_567 }, stock: 1207, averages: 9679,
    recent: [{ at: now - 60, what: 'bought', name: 'Sable Fin', quantity: 10, price: 490 }, { at: now - 90, what: 'offers', name: 'Fer', quantity: 1, price: 68 }],
  })
  expect(await screen.findByText('Dofus est écouté')).toBeInTheDocument()
  expect(plain()).toContain('Kiwi-Bleu1 234 567 kamas')
  expect(plain()).toContain('1 207 objets')
  expect(plain()).toContain('Acheté : 10 × Sable Fin')
  expect(plain()).toContain('Prix de l’HDV : Fer')
})
test('échec : la raison est donnée', async () => {
  show({ phase: 'failed', error: 'Npcap n’a pas pu être chargé.' })
  expect(await screen.findByRole('alert')).toHaveTextContent('Npcap n’a pas pu être chargé.')
})
