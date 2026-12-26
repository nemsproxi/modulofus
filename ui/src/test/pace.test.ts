import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import DungeonsModule from '../lib/DungeonsModule.svelte'
import { circuit, fields, fieldWorth, resources } from '../lib/harvest'
import HarvestModule from '../lib/HarvestModule.svelte'
import { clock, forget, hourly, note, pace } from '../lib/pace'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
let now = 1_000_000
beforeEach(() => {
  localStorage.clear()
  vi.spyOn(Date, 'now').mockImplementation(() => now)
  Object.defineProperty(navigator, 'clipboard', { value: { writeText: async () => {} }, configurable: true })
  invoke.mockReset()
  invoke.mockImplementation((async (c: string, a?: { items: number[] }) => (c === 'craft_worth' ? a!.items.map((i) => [i, 10, 5]) : undefined)) as never)
})
afterEach(() => { vi.mocked(Date.now).mockRestore() })
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')
const id = (name: string) => resources.find((r) => r.name === name)!.id

test('durées : moyenne des cinq dernières, sans les pauses ni les clics de trop', () => {
  expect([note('a', 5000), note('a', 3 * 3_600_000), pace('a')]).toEqual([false, false, null])
  for (const m of [60, 1, 2, 3, 4, 5]) note('a', m * 60_000)
  expect(pace('a')).toEqual({ ms: 180_000, tries: 5 })
  forget('a')
  expect(pace('a')).toBeNull()
  expect([hourly(100, 180_000), clock(185_000), clock(3_900_000)]).toEqual([2000, '3 min 05', '1 h 05'])
})
test('valeur d’un tour : prix manquants signalés, banc partagé compté une fois au moins cher', () => {
  const [a, b] = [id('Goujon'), id('Truite')]
  const zone = fields([a, b])[0]
  const loop = circuit(zone.stops, 80)
  const count = loop.reduce((s, p) => s + p.count, 0)
  expect(fieldWorth([a, b], zone.key, loop, new Map([[a, 7], [b, 3]]))).toEqual({ value: count * 3, unknown: 0 })
  expect(fieldWorth([a, b], zone.key, loop, new Map([[a, 7]]))).toEqual({ value: count * 7, unknown: 1 })
  expect(fieldWorth([a], zone.key, loop, new Map())).toEqual({ value: 0, unknown: 1 })
})
test('récolte : un tour complet donne un gain par heure, un saut dans la liste non', async () => {
  localStorage.setItem('harvest', JSON.stringify({ picked: [id('Blé')], most: 3, job: 'Paysan' }))
  render(HarvestModule, { state: sample() })
  await user.click(screen.getAllByRole('button', { name: /\d+ carte/ })[0])
  const next = () => user.click(screen.getByRole('button', { name: /^Copier (le départ|la suite)/ }))
  await next()
  await user.click(screen.getByRole('button', { name: /^Carte 3 :/ }))
  now += 60_000
  await next()
  expect(plain()).toMatch(/Par heure ?à mesurer/)
  await next(); await next()
  now += 60_000
  await next()
  expect(plain()).toMatch(/Par heure ?[\d ]+ ?Un tour ?1 min 00/)
})
test('donjon : chronomètre d’un run, gain par heure et effacement', async () => {
  render(DungeonsModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'bouftou royal{Enter}')
  await user.click(screen.getByRole('button', { name: 'Chronométrer' }))
  now += 600_000
  await user.click(screen.getByRole('button', { name: 'Run fini' }))
  expect(plain()).toMatch(/10 min 00 ?sur 1/)
  await user.click(screen.getByRole('tab', { name: 'Rentabilité' }))
  await user.click(screen.getByRole('button', { name: 'Voir plus' }))
  expect(plain()).toMatch(/[+−][\d ]+ \/ h/)
  await user.click(screen.getByRole('button', { name: /^Cour du Bouftou Royal/ }))
  await user.click(screen.getByRole('button', { name: 'effacer' }))
  expect(plain()).not.toContain('10 min 00')
})
