import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import BackgroundSettings from '../lib/BackgroundSettings.svelte'
import Launcher from '../lib/Launcher.svelte'
import ListenHelp from '../lib/ListenHelp.svelte'
import NetworkModule from '../lib/NetworkModule.svelte'
import type { NetStatus } from '../workshop'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const now = 1_798_200_000
const off: NetStatus = { phase: 'off', error: null, traffic: false, lost: false, kamas: {}, stock: 0, averages: 0, recent: [] }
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
  expect(plain()).toContain('Ton stock1 207 objets')
  expect(screen.getByText('Reçu dernièrement').closest('details')!.open, 'le détail reste replié').toBe(false)
  expect(plain()).toContain('Acheté : 10 × Sable Fin')
  expect(plain()).toContain('Prix de l’HDV : Fer')
})
test('échec : la raison est donnée', async () => {
  show({ phase: 'failed', error: 'Npcap n’a pas pu être chargé.' })
  expect(await screen.findByRole('alert')).toHaveTextContent('Npcap n’a pas pu être chargé.')
})
test('l’écoute ne comprend plus le jeu : plus rien ne laisse croire que ses prix sont à jour', async () => {
  const { unmount } = show({ phase: 'listening', traffic: true, lost: true, stock: 1207, kamas: { 'Kiwi-Bleu': 5 } })
  expect(await screen.findByRole('alert')).toHaveTextContent(/ne comprend plus Dofus, sans doute depuis sa dernière mise à jour. Une nouvelle version de ModuloFus est nécessaire/)
  expect(plain()).toContain('la lecture automatique prend le relais')
  expect(plain()).not.toMatch(/Dofus est écouté|1 207/)
  unmount()
  const state = sample()
  state.settings.panels.screen.enabled = false
  render(NetworkModule, { state })
  expect(await screen.findByText(/active la lecture automatique/)).toBeInTheDocument()
})
test('activée depuis une liste vide : s’il manque Npcap, tout se fait sur place', async () => {
  show({ phase: 'missing' }).unmount()
  const state = sample()
  const { rerender } = render(ListenHelp, { state })
  expect(screen.queryByRole('button', { name: 'Installer Npcap' })).toBeNull()
  await user.click(screen.getByRole('button', { name: "Activer l'écoute réseau" }))
  expect(invoke).toHaveBeenCalledWith('set_enabled', { id: 'network', on: true })
  const on = sample()
  on.settings.panels.network.enabled = true
  await rerender({ state: on })
  expect(await screen.findByRole('button', { name: 'Installer Npcap' })).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: "Activer l'écoute réseau" })).toBeNull()
})
test('réglages : la ligne de l’écoute dit ce qui ne va pas', async () => {
  show({ phase: 'listening', traffic: true, lost: true }).unmount()
  const state = sample()
  state.settings.panels.network.enabled = true
  render(BackgroundSettings, { state })
  expect(await screen.findByText('Ne comprend plus Dofus depuis sa mise à jour')).toBeInTheDocument()
})
test('fenêtre principale : dit une fois, et retiré dès que l’écoute comprend de nouveau', async () => {
  const lost = { phase: 'listening', traffic: true, lost: true } as const
  show(lost).unmount()
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
  try {
    render(Launcher, { state: sample() })
    expect(await screen.findByText(/ne comprend plus Dofus/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Refermer' }))
    await vi.advanceTimersByTimeAsync(60_000)
    expect(screen.queryByText(/ne comprend plus Dofus/), 'refermé, il ne revient pas tout seul').toBeNull()
    await user.click(screen.getByRole('button', { name: 'Mes modules' }))
    expect(screen.getByText(/ne comprend plus Dofus/), 'mais il reste lisible').toBeInTheDocument()
    invoke.mockImplementation((async (c: string) => (c === 'net_status' ? { ...off, phase: 'listening', traffic: true } : undefined)) as never)
    await vi.advanceTimersByTimeAsync(60_000)
    expect(screen.queryByText(/ne comprend plus Dofus/)).toBeNull()
  } finally { vi.useRealTimers() }
})
