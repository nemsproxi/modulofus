import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import GlanceView from '../lib/GlanceView.svelte'
import ScreenModule from '../lib/ScreenModule.svelte'
import type { Glance } from '../workshop'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const now = 1_798_200_000
const status = { error: null as string | null, trades: 3, recent: [
  { id: 1, name: 'Anneau Ouroboulos', average: 42_000, offers: [[1, 41_500], [10, null]], market: true, at: now - 60 },
  { id: 2, name: 'Sable Fin', average: 62, offers: [], market: false, at: now - 20 },
] }
beforeEach(() => {
  vi.spyOn(Date, 'now').mockReturnValue(now * 1000)
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'screen_status' ? status : undefined)) as never)
})
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')
const glance = (more: Partial<Glance>): Glance => ({
  id: 1, name: 'Anneau', craftable: true, craft: 23_960, craftEstimated: false, missing: 0, market: 41_500, marketAt: now - 7200, average: 42_000, old: false, ...more,
})

test('au survol : craft et premier prix HDV, le moins cher en avant', () => {
  const { container } = render(GlanceView, { glance: glance({}) })
  expect(plain()).toContain('Craft 23 960')
  expect(plain()).toContain('HDV 41 500 il y a 2 h')
  expect(container.querySelector('.best')).toHaveTextContent('Craft')
})
test('au survol : sans offre relevée, le prix moyen est annoncé comme tel', () => {
  render(GlanceView, { glance: glance({ market: null, marketAt: null, craft: null, missing: 3 }) })
  expect(plain()).toContain('Craft 3 prix à voir')
  expect(plain()).toContain('Moyen 42 000')
  expect(plain()).not.toContain('HDV')
})
test('au survol : une ressource qui ne se fabrique pas', () => {
  render(GlanceView, { glance: glance({ craftable: false, craft: null, average: null, market: null, marketAt: null }) })
  expect(plain()).not.toContain('Craft')
  expect(plain()).toContain('Prix pas encore vu')
})
test('le module montre ce qu’il a relevé', async () => {
  render(ScreenModule, { state: sample() })
  expect(await screen.findByText('Anneau Ouroboulos')).toBeInTheDocument()
  expect(plain()).toContain('1 : 41 500, 10 : aucune offre')
  expect(plain()).toContain('Achats et ventes notés depuis le chat : 3')
  await user.click(screen.getByRole('switch', { name: 'Petite fenêtre au survol' }))
  expect(invoke).toHaveBeenCalledWith('set_glance', { on: false })
})
test('lecture impossible : la raison est donnée', async () => {
  status.error = 'Windows ne sait pas lire le texte.'
  render(ScreenModule, { state: sample() })
  expect(await screen.findByText('Windows ne sait pas lire le texte.')).toBeInTheDocument()
  status.error = null
})
