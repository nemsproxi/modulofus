import { expect, test } from 'vitest'
import theme from '../theme.css?raw'
import { themes } from '../lib/themes'

/** Chaque texte se lit sur chaque fond où il se pose, dans tous les thèmes. */
const css: string = theme
const read = (selector: string) => {
  const at = css.indexOf(`${selector} {`)
  if (at < 0) throw new Error(`absent de theme.css : ${selector}`)
  return Object.fromEntries([...css.slice(at, css.indexOf('}', at)).matchAll(/--([\w-]+): (#[0-9a-f]{6});/g)].map((m) => [m[1], m[2]]))
}
type Rgb = number[]
const rgb = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
const mix = (a: Rgb, b: Rgb, part: number) => a.map((v, i) => v * part + b[i] * (1 - part))
const light = (c: Rgb) => { const [r, g, b] = c.map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b }
const ratio = (a: Rgb, b: Rgb) => { const [x, y] = [light(a), light(b)]; return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05) }
const groups = ['kamas', 'monde', 'aventure', 'outils'].map((g) => [g, read(`[data-group='${g}']`).h] as const)

test.each(themes)('contraste du thème $name', ({ id }) => {
  const t = { ...read(':root'), ...(id ? read(`:root[data-theme='${id}']`) : {}) }
  const low: string[] = []
  const check = (what: string, text: Rgb, under: Rgb) => { const k = ratio(text, under); if (k < 4.5) low.push(`${what} : ${k.toFixed(2)}`) }
  const hover = (c: Rgb) => mix([255, 255, 255], c, 0x14 / 255)
  for (const on of ['bg', 'field', 'lift', 'bar']) {
    for (const text of ['ink', 'mut', 'warn']) {
      check(`${text} sur ${on}`, rgb(t[text]), rgb(t[on]))
      if (text !== 'warn') check(`${text} sur ${on} survolé`, rgb(t[text]), hover(rgb(t[on])))
    }
    for (const [name, h] of groups) check(`${name} sur ${on}`, rgb(h), rgb(t[on]))
  }
  for (const [name, h] of groups) check(`texte sur ${name}`, rgb(t.hink), rgb(h))
  check('texte sur fond clair', rgb(t.bg), rgb(t.ink))
  check('choix coché', rgb(t.ink), mix(rgb(t.off), rgb(t.field), 0.75))
  expect(low).toEqual([])
})
