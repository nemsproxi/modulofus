import readme from '../../../README.md?raw'
import { expect, test } from 'vitest'
import { background, groups } from '../lib/modules'

test('le README nomme les fenêtres et les onglets comme à l’écran, dans l’ordre de la barre', () => {
  const rows = readme.split('\n').filter((l) => l.startsWith('| ')).map((l) => l.split('|').slice(1, -1).map((c) => c.trim()))
  const windows = rows.filter((r) => r.length === 3).slice(1)
  let last = ''
  const told = windows.map(([pane, tab]) => [(last = pane || last), tab].filter(Boolean).join(' > '))
  const shown = groups.flatMap((g) => g.panes).flatMap((p) => p.tabs?.map((t) => `${p.name} > ${t.name}`) ?? [p.name])
  expect(told).toEqual(shown)
  expect(rows.filter((r) => r.length === 2).slice(1).map(([name]) => name).sort()).toEqual(background.map((b) => b.name).sort())
})
