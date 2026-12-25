/** Grille de combat : 14 cases par rang, un rang sur deux décalé d'une demi-case. */
const WIDTH = 14
const ROWS = 40
export const CELLS = WIDTH * ROWS

export interface Spot { x: number; y: number }
/** Quarts de tour dans le sens horaire. */
export type Turn = 0 | 1 | 2 | 3

/** Position en cases : x vers le bas à droite, y vers le bas à gauche. */
export function spot(cell: number): Spot {
  const [row, col] = [Math.floor(cell / WIDTH), cell % WIDTH]
  return { x: col + Math.ceil(row / 2), y: Math.floor(row / 2) - col }
}
export function id({ x, y }: Spot): number | null {
  const row = x + y
  const col = x - Math.ceil(row / 2)
  return row < 0 || row >= ROWS || col < 0 || col >= WIDTH ? null : row * WIDTH + col
}
/** Centre d'une case à l'écran, en largeurs de case. */
export function center(cell: number): Spot {
  const row = Math.floor(cell / WIDTH)
  return { x: (cell % WIDTH) + (row % 2) / 2 + 0.5, y: row / 4 + 0.25 }
}
/** Case sous un point de l'écran. */
export function at(x: number, y: number): number | null {
  const [a, b] = [x - 0.5, (y - 0.25) * 2]
  return id({ x: Math.round(a + b), y: Math.round(b - a) })
}
/** Case de l'autre côté de `around`, à la même distance. `null` : hors de la grille. */
export function mirror(cell: number, around: number): number | null {
  const [a, b] = [spot(cell), spot(around)]
  return id({ x: 2 * b.x - a.x, y: 2 * b.y - a.y })
}
/** Case à viser depuis `me` pour que le sort, tourné de `turn` quarts de tour horaires, arrive sur `target`. */
export function aim(me: number, target: number, turn: Turn): number | null {
  const [a, b] = [spot(me), spot(target)]
  let [dx, dy] = [b.x - a.x, b.y - a.y]
  // Défaire un quart de tour horaire : (dx, dy) venait de (dy, -dx).
  for (let i = 0; i < turn; i++) [dx, dy] = [dy, -dx]
  return id({ x: a.x + dx, y: a.y + dy })
}
