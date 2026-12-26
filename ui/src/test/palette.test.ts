import { fireEvent, render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample, type AppState } from '../api'
import { actions, readTimer } from '../lib/actions'
import { spoken } from '../lib/desk'
import ModuleView from '../lib/ModuleView.svelte'
import Palette from '../lib/Palette.svelte'
import type { Round } from '../workshop'
import demo from './demo.json'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
let round: Round | null
let refuse = ''
let basket = true
const ring = { id: 18424, name: 'Anneau Ouroboulos', kind: 'Anneau', level: 80, icon: 9321, equipment: true, craftable: true }
beforeEach(() => {
  localStorage.clear()
  ;[round, refuse, basket] = [null, '', true]
  invoke.mockReset()
  invoke.mockImplementation((async (c: string, a: { text: string }) => {
    if (c === refuse) throw 'Rien à vendre.'
    if (c === 'round_buy' && basket) round = demo.round as Round
    if (c === 'round_sell') round = demo.round_sale as Round
    if (c === 'round_stop') round = null
    if (c === 'round_get') return round
    if (c === 'craft_search') return 'anneau ouroboulos'.includes(a.text) ? [ring] : []
    if (c === 'search_details') return [{ ...demo.search_details[0], stock: 2 }]
  }) as never)
})
const show = (state: AppState = sample()) => render(Palette, { state })
const ask = (text: string) => user.type(screen.getByRole('searchbox'), text)
const calls = () => invoke.mock.calls.map(([c]) => c)

test('un minuteur se dit de plusieurs façons', () => {
  const cases: [string, [string, number] | null][] = [
    ['minuteur 10', ['Minuteur', 600]], ['min 10', ['Minuteur', 600]], ['Minuteur 1h30 enclos', ['enclos', 5400]], ['minuteur mon four 45', ['mon four', 2700]], ['timer 10 min', ['Minuteur', 600]],
    ['10 min', ['Minuteur', 600]], ['1h30', ['Minuteur', 5400]], ['90s', ['Minuteur', 90]],
    ['10', null], ['minuteur', null], ['mineur 12', null], ['12 mines', null], ['', null], ['minuteur 0', null],
  ]
  for (const [text, want] of cases) expect(readTimer(text), text).toEqual(want && { text: want[0], seconds: want[1] })
  expect([spoken(600), spoken(3600), spoken(5400), spoken(3900), spoken(90), spoken(3630)]).toEqual(['10 min', '1 h', '1 h 30', '1 h 05', '90 s', '1:00:30'])
})
test('les mots courants mènent à la bonne action', () => {
  const first = (text: string) => actions(text, sample(), null)[0]?.name
  const named = (text: string) => actions(text, sample(), null).map((a) => a.name)
  expect(named('courses').slice(0, 2), 'l’onglet de ce nom, puis sa tournée').toEqual(['Courses', 'Faire les courses'])
  expect(named('prix').slice(0, 2)).toEqual(['Prix à revoir', 'Revoir les prix'])
  expect(first('faire les courses')).toBe('Faire les courses')
  expect(first('vendre')).toBe('Faire les ventes')
  expect(first('ventes'), 'la fenêtre de ce nom, comme dans la barre').toBe('Ventes')
  expect(first('faire les ventes')).toBe('Faire les ventes')
  expect(first('absence')).toBe('Ventes')
  expect(first('revoir')).toBe('Revoir les prix')
  expect(first('prune')).toBe('Prune')
  expect(first('donjons')).toBe('Donjons')
  expect(first('métiers')).toBe('Métiers')
  expect(first('minuteur')).toBe('Minuteur 10 min')
  expect(first('zzz')).toBeUndefined()
  expect(actions('s', sample(), null).length, 'jamais plus de trois').toBeLessThanOrEqual(3)
  expect(actions('courses', sample(), demo.round as Round).map((a) => a.id)).toEqual(expect.arrayContaining(['skip', 'stop']))
  // Un mot voisin ne passe pas devant l'objet qui le porte.
  expect(actions('rune', sample(), null)[0].rank).toBeGreaterThan(1)
})
test('ce qui se lance demande le mot entier, sinon les objets qui commencent pareil passent devant', async () => {
  const rank = (text: string, round: Round | null = null) => actions(text, sample(), round).find((a) => 'round' in a.does || 'timer' in a.does)!.rank
  for (const text of ['cour', 'vent', 'minu', 'faire les cour']) expect(rank(text), text).toBeGreaterThan(1)
  for (const text of ['courses', 'ventes', 'minuteur', 'chrono', 'faire les courses']) expect(rank(text), text).toBeLessThanOrEqual(1)
  expect(rank('arre', demo.round as Round)).toBeGreaterThan(1)
  expect(actions('alma', sample(), null)[0].rank, 'ouvrir une fenêtre ne lance rien').toBe(1)
  // Entrée tapée avant la réponse du moteur : elle attend les objets.
  const before = invoke.getMockImplementation()!
  const small = { ...ring, id: 999, name: "Minuscule Essai" }
  invoke.mockImplementation((async (c: string, a: never) => (c === 'craft_search' ? new Promise((r) => setTimeout(() => r([small]), 30)) : before(c, a))) as never)
  show()
  await ask('minu{Enter}')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: '999' }))
  expect(calls()).not.toContain('desk_change')
})
test('Entrée maintenue ou tapée deux fois ne lance qu’une fois', async () => {
  const before = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a: never) => { if (c === 'desk_change') await new Promise((r) => setTimeout(r, 30)); return before(c, a) }) as never)
  show()
  const started = () => calls().filter((c) => c === 'desk_change').length
  await ask('minuteur 10')
  const field = screen.getByRole('searchbox')
  await fireEvent.keyDown(field, { key: 'Enter', repeat: true })
  await new Promise((r) => setTimeout(r, 10))
  expect(started(), 'encore enfoncée depuis avant').toBe(0)
  await ask('{Enter}{Enter}')
  await user.click(screen.getByRole('option', { name: /Minuteur 10 min/ }))
  await vi.waitFor(() => expect(calls()).toContain('close_palette'))
  expect(started()).toBe(1)
  await ask('minuteur 5{Enter}')
  await vi.waitFor(() => expect(started(), 'le suivant part').toBe(2))
})
test('minuteur : lancé, module réveillé, main rendue au jeu, et dit près de la souris', async () => {
  show()
  await ask('minuteur 10{Enter}')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('tell', { what: { big: '10 min', line: 'Minuteur lancé' } }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { addTimer: { text: 'Minuteur', seconds: 600 } } })
  expect(invoke, 'coupé, il ne sonnerait pas').toHaveBeenCalledWith('set_enabled', { id: 'timers', on: true })
  expect(calls().indexOf('close_palette')).toBeLessThan(calls().indexOf('tell'))
})
test('tournées : lancées depuis la recherche, le premier objet annoncé au jeu', async () => {
  localStorage.setItem('gardes', '[7]')
  show()
  await ask('faire les courses{Enter}')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('tell', { what: { leg: demo.round.legs[0] } }))
  expect(invoke).toHaveBeenCalledWith('close_palette', { to: 'game' })
  round = null
  await user.click(await screen.findByRole('button', { name: 'Arrêter la tournée' }))
  await user.click(await screen.findByRole('button', { name: 'Faire les ventes' }))
  expect(invoke).toHaveBeenCalledWith('round_sell', { kept: [7], offering: null })
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('tell', { what: expect.objectContaining({ who: 'Prune' }) }))
})
test('rien à acheter ou refus : la raison, et la recherche reste ouverte', async () => {
  basket = false
  const { unmount } = show()
  await ask('faire les courses{Enter}')
  expect(await screen.findByRole('alert')).toHaveTextContent('Ta liste de courses est vide')
  expect(calls()).not.toContain('close_palette')
  await ask(' ')
  expect(screen.queryByRole('alert')).toBeNull()
  unmount()
  refuse = 'round_sell'
  show()
  await user.click(await screen.findByRole('button', { name: 'Faire les ventes' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Rien à vendre.')
})
test('un personnage ou un module, par son nom', async () => {
  show()
  await ask('prune{Enter}')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('activate', { id: 2 }))
  expect(invoke, 'la fenêtre affichée reste devant').toHaveBeenCalledWith('close_palette', { to: 'opened' })
  await ask('almanax{Enter}')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('open_on', { id: 'almanax', target: '' }))
})
test('un objet : prix, stock et bénéfice du craft sur sa ligne', async () => {
  show()
  await ask('ouro')
  const row = await screen.findByRole('option', { name: /Anneau Ouroboulos.*41\s?500.*en stock\s*2.*Brise\s*\+28\s?280/ })
  expect(row).toHaveAttribute('aria-selected', 'true')
})
test('rien de tapé : les actions courantes d’un clic, et le minuteur s’écrit tout seul', async () => {
  show()
  expect(screen.getAllByRole('button').map((b) => b.textContent)).toEqual(['Courses', 'Vendre', 'Prix', 'Minuteur', 'Kiwi-Bleu', 'Prune'])
  await user.click(screen.getByRole('button', { name: 'Lancer un minuteur' }))
  expect(screen.getByRole('searchbox')).toHaveValue('minuteur ')
  expect(screen.getAllByRole('option')).toHaveLength(3)
})
test('rien de tapé : trois conseils au plus, après ses propres lieux, et jamais plus de huit lignes', async () => {
  const base = invoke.getMockImplementation()!
  let places = 1
  invoke.mockImplementation((async (c: string, a: never) => {
    if (c === 'todo_get') return demo.todo_get
    if (c === 'desk_get') return { ...demo.desk_get, favorites: [], places: Array.from({ length: places }, (_, i) => ({ id: i, name: `Enclos ${i}`, x: i, y: 4 })) }
    return base(c as never, a)
  }) as never)
  const lines = () => screen.queryAllByRole('option').map((o) => o.textContent!.replace(/\s+/g, ' ').trim())
  const { unmount } = show()
  await vi.waitFor(() => expect(lines()).toHaveLength(4))
  expect(lines()[0]).toMatch(/^Enclos 0/)
  expect(lines()[1]).toMatch(/^Écailles d'Ouroboulos ?1 lot à remettre en vente ?79 380$/)
  // Au clavier comme le reste, et la main passe à la fenêtre ouverte.
  await ask('{ArrowDown}{ArrowDown}{ArrowDown}{Enter}')
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'craft', target: '18424' })
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith('close_palette', { to: 'opened' }))
  expect(invoke.mock.calls.filter(([c]) => c === 'todo_get'), 'une fois par ouverture').toHaveLength(1)
  await ask('astrub')
  await vi.waitFor(() => expect(lines()[0]).toMatch(/astrub/i))
  expect(lines().join()).not.toContain('à remettre en vente')
  unmount()
  places = 7
  show()
  expect(lines(), 'la hauteur de la dernière fois, tout de suite').toHaveLength(4)
  await vi.waitFor(() => expect(lines()).toHaveLength(8))
  expect(lines()[7]).toMatch(/^Écailles/)
})
test('réglages, conseils, fournée et pannes : le bon endroit', async () => {
  const first = (text: string) => { const a = actions(text, sample(), null)[0]; return a && ('drawer' in a.does ? a.does.drawer : 'open' in a.does ? `${a.does.open} ${a.does.target}` : null) }
  expect(Object.fromEntries(['réglages', 'que faire', 'fournée', 'npcap', 'écoute', 'mise à jour', 'diagnostic', 'prix partagés', 'un souci'.slice(3)].map((q) => [q, first(q)]))).toEqual({
    'réglages': 'settings', 'que faire': 'todo', 'fournée': 'ideas batch', npcap: 'settings network', 'écoute': 'settings network', 'mise à jour': 'settings update', diagnostic: 'settings help', 'prix partagés': 'settings share', souci: 'settings help',
  })
  show()
  await ask('npcap{Enter}')
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith('close_palette', { to: 'opened' }))
  expect(invoke).toHaveBeenCalledWith('open_drawer', { name: 'settings network' })
})
test('liste courte : huit lignes, la suite en descendant', async () => {
  show()
  await ask('bouf')
  expect(screen.getAllByRole('option')).toHaveLength(8)
  await ask('{ArrowDown}'.repeat(8))
  await vi.waitFor(() => expect(screen.getAllByRole('option').length).toBeGreaterThan(8))
})
test('Prix & craft s’ouvre sur l’onglet demandé, et ignore une demande vide', async () => {
  let target = 'shopping'
  const before = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a: never) => (c === 'take_target' ? target : before(c, a))) as never)
  const place = { id: 'craft', state: sample() } as const
  const { unmount } = render(ModuleView, place)
  await vi.waitFor(() => expect(screen.getByRole('tab', { name: 'Courses' })).toHaveAttribute('aria-selected', 'true'))
  unmount()
  target = ''
  render(ModuleView, place)
  await new Promise((r) => setTimeout(r, 20))
  expect(calls()).not.toContain('craft_sheet')
})
