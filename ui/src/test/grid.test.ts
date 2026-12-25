import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test } from 'vitest'
import BattleGrid from '../lib/BattleGrid.svelte'
import { aim, at, CELLS, center, id, mirror, spot, type Turn } from '../lib/grid'

const user = userEvent.setup()
beforeEach(() => localStorage.clear())

test('chaque case a une position et la retrouve', () => {
  for (let c = 0; c < CELLS; c++) expect(id(spot(c))).toBe(c)
  expect(id({ x: 0, y: 999 })).toBeNull()
})
test('symétrie : même distance de l’autre côté, ou rien hors de la carte', () => {
  const [me, boss] = [200, 214]
  const there = mirror(me, boss)!
  const [a, b, c] = [spot(me), spot(boss), spot(there)]
  expect([b.x - a.x, b.y - a.y]).toEqual([c.x - b.x, c.y - b.y])
  expect(mirror(there, boss)).toBe(me)
  expect(mirror(279, 0)).toBeNull()
})
test('viser : le sort tourné dans le sens horaire à l’écran arrive sur la cible', () => {
  const me = 285
  for (const target of [300, 257, 341]) {
    for (const turn of [1, 2, 3] as Turn[]) {
      const cell = aim(me, target, turn)!
      // Angle mesuré sur l'écran, où la hauteur d'une case vaut la moitié de sa largeur.
      const angle = (c: number) => { const [p, q] = [center(c), center(me)]; return Math.atan2((p.y - q.y) * 2, p.x - q.x) }
      const turned = (((angle(target) - angle(cell)) * 180) / Math.PI + 720) % 360
      expect(turned, `${target} ${turn}`).toBeCloseTo(turn * 90, 5)
    }
  }
})
test('un clic au milieu d’une case la trouve', () => {
  for (const c of [0, 13, 14, 285, 559]) expect(at(center(c).x, center(c).y)).toBe(c)
})
test('placer les deux et lire les cases', async () => {
  const { container } = render(BattleGrid)
  const cells = () => container.querySelectorAll('polygon')
  expect(cells()).toHaveLength(CELLS)
  await user.click(cells()[285])
  await user.click(cells()[300])
  expect(container.querySelector('.me')).toBe(cells()[285])
  expect(container.querySelector('.target')).toBe(cells()[300])
  expect(container.querySelectorAll('polygon.mine')).toHaveLength(1)
  expect(container.querySelectorAll('polygon.theirs')).toHaveLength(1)
  expect(container.querySelectorAll('polygon.aim')).toHaveLength(0)
  await user.selectOptions(screen.getByRole('combobox', { name: 'Confusion' }), '1')
  expect(container.querySelectorAll('polygon.aim')).toHaveLength(1)
  const at = () => [...cells()].indexOf(container.querySelector('polygon.aim')!)
  const clockwise = at()
  expect(clockwise).toBe(aim(285, 300, 1))
  await user.selectOptions(screen.getByRole('combobox', { name: 'Confusion' }), '1 Pi/2 contre horaire')
  expect(at()).toBe(aim(285, 300, 3))
})
