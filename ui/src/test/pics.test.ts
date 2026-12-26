import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import CraftModule from '../lib/CraftModule.svelte'
import DealsModule from '../lib/DealsModule.svelte'
import DungeonsModule from '../lib/DungeonsModule.svelte'
import IdeasModule from '../lib/IdeasModule.svelte'
import ItemPic from '../lib/ItemPic.svelte'
import LootModule from '../lib/LootModule.svelte'
import StockModule from '../lib/StockModule.svelte'
import TradesModule from '../lib/TradesModule.svelte'
import demo from './demo.json'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const asked = () => invoke.mock.calls.filter(([c]) => c === 'search_details').map(([, a]) => (a as { items: number[] }).items)
beforeEach(() => {
  localStorage.clear()
  invoke.mockReset()
  invoke.mockImplementation((async (c: string, a: { items: number[] }) =>
    c === 'search_details' ? a.items.map((id) => ({ id, icon: id + 1_000_000 })) : (demo as Record<string, unknown>)[c]) as never)
})
const images = () => [...document.querySelectorAll('img')].map((i) => Number(/item\/(\d+)-64/.exec(i.src)![1]))
const ring = demo.craft_sheet.item

test('le numéro d’image déjà envoyé suffit : rien n’est demandé au moteur', async () => {
  for (const module of [StockModule, IdeasModule, DealsModule]) {
    const { unmount } = render(module, { state: sample() })
    await screen.findAllByText(ring.name)
    expect(images()).toContain(ring.icon)
    unmount()
  }
  render(CraftModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Classement' }))
  await screen.findByText(ring.name)
  expect(images()).toContain(ring.icon)
  await user.click(screen.getByRole('tab', { name: 'Courses' }))
  await screen.findByTestId('shopping-total')
  expect(images()).toContain(demo.resource.item.icon)
  expect(asked()).toEqual([])
})
test('une liste sans image les demande en une fois, et une seule', async () => {
  const { unmount } = render(TradesModule, { state: sample() })
  await vi.waitFor(() => expect(images()).toContain(ring.id + 1_000_000))
  expect(asked()).toHaveLength(1)
  expect(new Set(asked()[0]).size).toBe(asked()[0].length)
  unmount()
  render(TradesModule, { state: sample() })
  await screen.findByTestId('balance')
  expect(asked(), 'déjà connues').toHaveLength(1)
})
test('plus d’objets que le moteur n’en rend d’un coup', async () => {
  for (let id = 500_000; id < 500_090; id++) render(ItemPic, { id })
  await vi.waitFor(() => expect(images()).toHaveLength(90))
  expect(asked().map((l) => l.length)).toEqual([80, 10])
})
test('butin et donjons', async () => {
  const { unmount } = render(LootModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'cuir de bouftou royal{Enter}')
  await vi.waitFor(() => expect(images()).toHaveLength(1))
  unmount()
  render(DungeonsModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'bouftou royal{Enter}')
  await vi.waitFor(() => expect(images().length).toBeGreaterThan(3))
})
test('hors ligne : un dessin de la même taille, puis les images au retour du réseau', async () => {
  const { container } = render(ItemPic, { icon: 77, size: 28 })
  const place = container.querySelector<HTMLElement>('.pic')!
  expect(place.style.width).toBe('28px')
  container.querySelector('img')!.dispatchEvent(new Event('error'))
  await vi.waitFor(() => expect(container.querySelector('svg')).not.toBeNull())
  expect(container.querySelector('img')).toBeNull()
  expect(place.style.width).toBe('28px')
  window.dispatchEvent(new Event('online'))
  await vi.waitFor(() => expect(container.querySelector('img')).not.toBeNull())
})
