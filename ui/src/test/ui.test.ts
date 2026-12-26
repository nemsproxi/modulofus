import { render, screen, within } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample, triggerName, type AppState } from '../api'
import AwayList from '../lib/AwayList.svelte'
import GanymedeModule from '../lib/GanymedeModule.svelte'
import GanymedeWatch from '../lib/GanymedeWatch.svelte'
import Launcher from '../lib/Launcher.svelte'
import Settings from '../lib/Settings.svelte'
import ModuleView from '../lib/ModuleView.svelte'
import { background, groups, placeOf } from '../lib/modules'
import { FOLDED, shell } from '../lib/shell.svelte'
import WindowsModule from '../lib/WindowsModule.svelte'
import engine from '../../../crates/core/src/settings.rs?raw'
import demo from './demo.json'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => { invoke.mockReset(); invoke.mockResolvedValue(undefined); localStorage.setItem('accueil', '1') })

function show(component: any, change: (s: AppState) => void = () => {}) {
  const state = sample()
  change(state)
  return render(component, { state })
}

test('les noms de raccourcis sont lisibles', () => {
  const key = (vk: number, more = {}) => triggerName({ key: { vk, ctrl: false, alt: false, shift: false, ...more } })
  expect([key(119), key(65, { ctrl: true, shift: true }), key(97), key(255)]).toEqual(['F8', 'Ctrl + Maj + A', 'Pavé 1', 'Touche 255'])
  expect(triggerName({ mouse: 'x2' })).toBe('Souris 5')
})

const open = (name: string) => user.click(screen.getByRole('button', { name }))
test("l'interrupteur active ou coupe un module", async () => {
  show(Launcher)
  expect(screen.queryByRole('switch')).toBeNull()
  await open('Mes modules')
  await user.click(screen.getByRole('switch', { name: 'Fenêtres & souris' }))
  expect(invoke).toHaveBeenCalledWith('set_enabled', { id: 'windows', on: false })
})
test('la barre ne montre que les modules actifs : un clic affiche ou masque', async () => {
  const { rerender } = show(Launcher)
  expect(screen.queryByRole('button', { name: 'Récolte' })).toBeNull()
  expect(screen.getByRole('button', { name: 'Fenêtres & souris' })).toHaveAttribute('aria-pressed', 'true')
  await open('Fenêtres & souris')
  expect(invoke).toHaveBeenCalledWith('hide_panel', { id: 'windows' })
  const hidden = sample()
  hidden.settings.panels.windows.visible = false
  await rerender({ state: hidden })
  await open('Fenêtres & souris')
  expect(invoke).toHaveBeenCalledWith('show_panel', { id: 'windows' })
})
test('nouveautés : trois lignes courtes, le reste sur demande', async () => {
  show(Launcher, (s) => { s.whatsNew = "- Fournée du jour, en haut de Bons plans : jusqu'à cinq crafts\n- Plus besoin de faire défiler. À acheter montre une liste\n- Trois\n- Quatre : la suite" })
  const lines = () => [...document.querySelectorAll('.news li')].map((l) => l.textContent)
  expect(lines()).toEqual(['Fournée du jour, en haut de Bons plans', 'Plus besoin de faire défiler', 'Trois'])
  await user.click(screen.getByRole('button', { name: 'Voir plus' }))
  expect(lines()).toHaveLength(4)
  expect(lines()[3]).toBe('Quatre : la suite')
})
test('demandée par la recherche : la fenêtre principale s’ouvre au bon endroit', async () => {
  let name = 'settings network'
  invoke.mockImplementation((async (c: string) => (c === 'take_drawer' ? name : undefined)) as never)
  const { unmount } = show(Launcher)
  await vi.waitFor(() => expect(screen.getByRole('button', { name: 'Détails : Écoute réseau' })).toHaveAttribute('aria-expanded', 'true'))
  unmount()
  name = 'settings help'
  const other = show(Launcher)
  await vi.waitFor(() => expect(screen.getByRole('button', { name: 'Diagnostic' })).toHaveFocus())
  other.unmount()
  name = 'todo'
  show(Launcher)
  expect(await screen.findByRole('heading', { name: 'Que faire maintenant' })).toBeInTheDocument()
})
test('objets suivis à bon prix : un nombre sur Bons plans, qui ouvre À acheter', async () => {
  let count = 2
  invoke.mockImplementation((async (c: string) => (c === 'watch_count' ? count : undefined)) as never)
  const on = (s: AppState) => { s.settings.panels.ideas.enabled = true }
  const { unmount } = show(Launcher, on)
  await user.click(await screen.findByRole('button', { name: 'Bons plans, 2 objets suivis à bon prix' }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'deals', target: 'watch' })
  unmount()
  count = 0
  show(Launcher, on)
  await open('Bons plans')
  expect(invoke).toHaveBeenCalledWith('hide_panel', { id: 'ideas' })
})
test('ventes parties pendant l’absence : un nombre sur Ventes, jusqu’à ce qu’elles soient vues', async () => {
  invoke.mockImplementation((async (c: string) => (c === 'away_get' ? demo.away_get : undefined)) as never)
  const on = (s: AppState) => { s.settings.panels.trades.enabled = true }
  const { unmount } = show(Launcher, on)
  await user.click(await screen.findByRole('button', { name: 'Ventes, du nouveau pour 2 personnages' }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'trades', target: '' })
  expect(await screen.findByRole('button', { name: 'Ventes' }), 'un second clic la masque').toBeInTheDocument()
  unmount()
  // Vu au clic, même si la fenêtre s'ouvre sur une saisie en cours.
  const again = show(Launcher, on)
  await screen.findByRole('button', { name: 'Ventes' })
  again.unmount()
  // Un personnage a du nouveau, plus ancien que ce qui a été vu d'un autre.
  localStorage.setItem('absences-vues', JSON.stringify({ [demo.away_get.list[0].name]: 9e9 }))
  const other = show(Launcher, on)
  await screen.findByRole('button', { name: 'Ventes, du nouveau pour 1 personnage' })
  other.unmount()
  const list = render(AwayList)
  await screen.findByRole('button', { name: /^Prune/ })
  list.unmount()
  show(Launcher, on)
  await vi.waitFor(() => expect(invoke.mock.calls.filter(([c]) => c === 'away_get').length).toBeGreaterThan(4))
  expect(screen.queryByRole('button', { name: /^Ventes, / })).toBeNull()
  localStorage.removeItem('absences-vues')
})
test('chaque module est rangé une seule fois, dans une fenêtre, un onglet ou les réglages', async () => {
  show(Launcher)
  await open('Mes modules')
  expect(screen.getAllByRole('switch').map((s) => s.getAttribute('aria-label'))).toEqual(['Prix & craft', 'Bons plans', 'Ventes', 'Brisage', 'Recherche', 'Où trouver', 'Chasse au trésor', 'Donjons', 'Almanax', 'Ganymède', 'Fenêtres & souris', 'Pense-bête'])
  const all = [...groups.flatMap((g) => g.panes.flatMap((p) => p.tabs?.map((t) => t.id) ?? [p.id])), ...background.map((b) => b.id)]
  expect(all.sort()).toEqual(Object.keys(sample().settings.panels).sort())
  // Le premier onglet porte le nom de la fenêtre dans le moteur.
  for (const p of groups.flatMap((g) => g.panes)) if (p.tabs) expect(p.tabs[0].id).toBe(p.id)
})
test('même répartition que le moteur', () => {
  const homes = Object.fromEntries([...engine.matchAll(/ModuleId::(\w+(?: \| ModuleId::\w+)*) => (?:Some\(ModuleId::(\w+)\)|None),/g)]
    .flatMap(([, ids, home]) => ids.split(' | ').map((id) => [id.replace('ModuleId::', '').toLowerCase(), home?.toLowerCase() ?? null])))
  expect(Object.keys(homes).length).toBeGreaterThan(7)
  for (const id of Object.keys(sample().settings.panels)) expect(placeOf(id)?.pane.id ?? null, id).toBe(id in homes ? homes[id] : id)
})
test('onglets et repli', async () => {
  localStorage.clear()
  const select = vi.fn()
  const { unmount } = render(ModuleView, { id: 'session', state: sample(), select })
  expect((await screen.findAllByRole('tab')).map((t) => t.textContent)).toEqual(['Achats & ventes', 'Prix à mettre', 'Session'])
  expect(screen.getByRole('tab', { name: 'Session' })).toHaveAttribute('aria-selected', 'true')
  await user.click(screen.getByRole('tab', { name: 'Prix à mettre' }))
  expect(select).toHaveBeenCalledWith('sell')
  await open('Replier Ventes')
  expect(screen.queryByRole('tab')).toBeNull()
  expect(shell.width).toBe(FOLDED)
  unmount()
  const { rerender } = render(ModuleView, { id: 'session', state: sample() })
  expect(await screen.findByRole('button', { name: 'Déplier Ventes' })).toBeInTheDocument()
  await rerender({ state: { ...sample(), alarms: ['Enclos'] } })
  expect(screen.getByRole('alert')).toHaveTextContent('Terminé : Enclos')
  localStorage.clear()
})
test('en arrière-plan : de simples interrupteurs, avec leurs détails', async () => {
  invoke.mockImplementation((async (c: string) => (c === 'share_status' ? { on: false, homes: {}, rooms: [], market: 0, error: null } : c === 'net_status' ? { phase: 'missing', kamas: {}, recent: [] } : undefined)) as never)
  show(Launcher, (s) => { s.settings.panels.share.enabled = true; s.settings.panels.network.enabled = false })
  await open('Réglages')
  expect(screen.getByRole('switch', { name: 'Lecture automatique' })).toBeChecked()
  expect(screen.getByRole('switch', { name: 'Prix partagés' }), 'actif seulement si le partage est accepté').not.toBeChecked()
  // Dit avant d'activer, sans rien ouvrir.
  expect(screen.getByText('Ankama peut y voir une infraction')).toBeInTheDocument()
  expect(screen.getByText('Envoie objet, lot, prix, heure, serveur')).toBeInTheDocument()
  await user.click(screen.getByRole('switch', { name: 'Écoute réseau' }))
  expect(invoke).toHaveBeenCalledWith('set_enabled', { id: 'network', on: true })
  expect(await screen.findByRole('button', { name: 'Installer Npcap' })).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: 'Masquer' }), 'pas de fenêtre dans la fenêtre').toBeNull()
  await user.click(screen.getByRole('switch', { name: 'Prix partagés' }))
  expect(invoke).toHaveBeenCalledWith('share_set', { on: true })
  expect(await screen.findByRole('combobox', { name: /Serveur de Kiwi/ })).toBeInTheDocument()
})
test('refermer le choix des fenêtres vaut « Plus tard » : le moteur ne reste pas en attente', async () => {
  for (const way of ['Refermer', 'Mes modules', 'Réglages']) {
    const { unmount } = show(Launcher, (s) => { s.choosing = true })
    invoke.mockClear()
    await open(way)
    expect(invoke, way).toHaveBeenCalledWith('skip_choice')
    unmount()
  }
  const { rerender } = show(Launcher, (s) => { s.choosing = true })
  await user.keyboard('{Escape}')
  expect(invoke).toHaveBeenCalledWith('skip_choice')
  await rerender({ state: sample() })
  expect(screen.queryByText(/Quelles fenêtres/)).toBeNull()
  await rerender({ state: { ...sample(), choosing: true } })
  expect(screen.getByText(/Quelles fenêtres/)).toBeInTheDocument()
})
test('une fenêtre repliée se déplie quand une autre lui demande de montrer quelque chose', async () => {
  localStorage.setItem('replie-search', '1')
  render(ModuleView, { id: 'search', state: sample() })
  expect(await screen.findByRole('button', { name: 'Déplier Recherche' })).toBeInTheDocument()
  shell.called = true
  expect(await screen.findByRole('searchbox')).toHaveFocus()
  expect(localStorage.getItem('replie-search')).toBe('0')
  localStorage.clear()
})
test('un message refermé ne se rouvre pas, un nouveau oui', async () => {
  const { rerender } = show(Launcher, (s) => { s.needsAdmin = true })
  await open('Refermer')
  expect(screen.queryByText(/lancé en administrateur/)).toBeNull()
  await rerender({ state: { ...sample(), needsAdmin: true, alarms: ['Enclos'] } })
  expect(screen.getByRole('alert')).toHaveTextContent('Terminé : Enclos')
  // La même alarme, vue puis sonnant de nouveau, se montre encore.
  await open('Refermer')
  expect(screen.queryByRole('alert')).toBeNull()
  await rerender({ state: { ...sample(), needsAdmin: true } })
  await rerender({ state: { ...sample(), needsAdmin: true, alarms: ['Enclos'] } })
  expect(screen.getByRole('alert')).toHaveTextContent('Terminé : Enclos')
})
const candidates = [
  { id: 1, title: 'Kiwi-Bleu - Iop - 3.8.4.9 - Release', name: 'Kiwi-Bleu', process: 'Dofus.exe', suggested: true },
  { id: 2, title: 'Prune - Cra - 3.8.4.9 - Release', name: 'Prune', process: 'Dofus.exe', suggested: true },
  { id: 9, title: 'Python 3.12 - Mozilla Firefox', name: 'Python 3.12', process: 'firefox.exe', suggested: false },
]
test('au lancement, le joueur coche ses fenêtres', async () => {
  const { rerender } = show(Launcher, (s) => { s.choosing = true; s.candidates = candidates })
  expect(screen.getByText('Quelles fenêtres sont tes personnages ?')).toBeInTheDocument()
  expect(screen.queryByRole('switch')).toBeNull()
  expect(screen.getByRole('checkbox', { name: /Kiwi-Bleu/ })).toBeChecked()
  expect(screen.getByRole('checkbox', { name: /Firefox/ })).not.toBeChecked()
  await user.click(screen.getByRole('checkbox', { name: /Prune/ }))
  // Une fenêtre s'ouvre pendant le choix : ce qui est déjà coché ou décoché ne bouge pas.
  const late = { id: 12, title: 'Mangue - Eni - 3.8.4.9', name: 'Mangue', process: 'Dofus.exe', suggested: true }
  await rerender({ state: { ...sample(), choosing: true, candidates: [...candidates, late] } })
  expect(screen.getByRole('checkbox', { name: /Prune/ })).not.toBeChecked()
  expect(screen.getByRole('checkbox', { name: /Mangue/ })).toBeChecked()
  await user.click(screen.getByRole('button', { name: 'Valider (2)' }))
  expect(invoke).toHaveBeenCalledWith('choose_windows', { ids: [1, 12] })
})
test('aucune fenêtre au lancement', async () => {
  show(Launcher, (s) => { s.choosing = true })
  expect(screen.getByText("Ouvre Dofus : il s'affichera ici")).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Plus tard' }))
  expect(invoke).toHaveBeenCalledWith('skip_choice')
})
test('une nouvelle fenêtre est annoncée, et le choix se rouvre', async () => {
  show(WindowsModule, (s) => { s.newWindows = 1 })
  expect(screen.getByText('1 nouvelle fenêtre Dofus')).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Choisir mes fenêtres' }))
  expect(invoke).toHaveBeenCalledWith('start_choice')
})
test('la croix masque sans couper le module', async () => {
  show(WindowsModule)
  await user.click(screen.getByRole('button', { name: 'Masquer' }))
  expect(invoke).toHaveBeenCalledWith('hide_window')
  expect(invoke).not.toHaveBeenCalledWith('set_enabled', expect.anything())
})
test("l'épingle", async () => {
  show(WindowsModule)
  const pin = screen.getByRole('button', { name: 'Garder par-dessus Dofus' })
  expect(pin).toHaveAttribute('aria-pressed', 'true')
  await user.click(pin)
  expect(invoke).toHaveBeenCalledWith('set_pinned', { on: false })
})

test('les comptes : afficher, sans nom, taille différente', async () => {
  show(WindowsModule, (s) => { s.accounts[1].sameShape = false; s.repeat = true })
  await user.click(screen.getByRole('button', { name: 'Prune' }))
  expect(invoke).toHaveBeenCalledWith('activate', { id: 2 })
  expect(screen.getByText('Non connecté')).toBeInTheDocument()
  expect(screen.getByText('Taille différente, clic décalé')).toBeInTheDocument()
})
test('aucun compte ouvert', () => {
  show(WindowsModule, (s) => { s.accounts = [] })
  expect(screen.getByText('Aucune fenêtre choisie')).toBeInTheDocument()
})
test("l'ordre se change au clavier et ignore les fenêtres sans nom", async () => {
  show(WindowsModule)
  screen.getByRole('button', { name: 'Déplacer Kiwi-Bleu' }).focus()
  await user.keyboard('{ArrowDown}')
  expect(invoke).toHaveBeenCalledWith('set_order', { names: ['Prune', 'Kiwi-Bleu'] })
})
test('le même clic : interrupteur, comptes cochés et bandeau', async () => {
  const { rerender } = show(WindowsModule)
  expect(screen.getByText('Ankama peut te sanctionner pour ça'), 'su avant de l’activer').toBeInTheDocument()
  await user.click(screen.getByRole('switch', { name: 'Même clic partout' }))
  expect(invoke).toHaveBeenCalledWith('set_repeat', { on: true })
  const on = { ...sample(), repeat: true }
  await rerender({ state: on })
  await user.click(screen.getByRole('checkbox', { name: 'Répéter sur Prune' }))
  expect(invoke).toHaveBeenCalledWith('set_checked', { name: 'Prune', on: false })
  expect(screen.getByRole('status')).toHaveTextContent('Même clic partout actif, F8 pour couper')
})
test('le bandeau est aussi dans la fenêtre principale, avec le vrai raccourci', () => {
  show(Launcher, (s) => { s.repeat = true; s.settings.bindings[2][0] = { mouse: 'middle' } })
  expect(screen.getByRole('status')).toHaveTextContent('Même clic partout actif, Molette pour couper')
})
test('sans raccourci pour couper, le bandeau ne ment pas', () => {
  show(Launcher, (s) => { s.repeat = true; s.settings.bindings.pop() })
  expect(screen.getByRole('status')).toHaveTextContent(/^Même clic partout actif$/)
})
test('administrateur et avertissement', async () => {
  show(Launcher, (s) => { s.needsAdmin = true; s.warning = 'Fichier abîmé.' })
  expect(screen.getByText('Dofus est en administrateur : relance ModuloFus en administrateur aussi.')).toBeInTheDocument()
  await user.click(within(screen.getByRole('alert')).getByRole('button', { name: 'Fermer' }))
  expect(invoke).toHaveBeenCalledWith('dismiss_warning')
})

test('Ganymède : ouvrir, coller, garder devant', async () => {
  const { rerender } = show(GanymedeModule)
  await user.click(screen.getByRole('button', { name: 'Ouvrir Ganymède' }))
  expect(invoke).toHaveBeenCalledWith('companion_open')
  await rerender({ state: { ...sample(), companionOpen: true } })
  await user.click(screen.getByRole('button', { name: 'Coller à ModuloFus' }))
  expect(invoke).toHaveBeenCalledWith('companion_beside')
  await user.click(screen.getByRole('switch', { name: 'Ganymède par-dessus Dofus' }))
  expect(invoke).toHaveBeenCalledWith('companion_pin', { on: false })
  await user.click(screen.getByRole('switch', { name: 'Ouvrir avec ModuloFus' }))
  expect(invoke).toHaveBeenCalledWith('companion_auto', { on: true })
})
test('Ganymède : trajets de l’étape, et copie au changement d’étape seulement', async () => {
  const step = (n: number, x: number) => ({ profile: 'Kiwi', guide: 'Le Dofus', step: n, steps: 9, spots: [{ x, y: -18 }] })
  let now = step(3, 5)
  invoke.mockImplementation((async (c: string) => (c === 'ganymede_step' ? now : undefined)) as never)
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
  const first = show(GanymedeModule)
  // Tourne à part : la copie continue quand un autre onglet est affiché.
  const watch = render(GanymedeWatch)
  await user.click(await screen.findByRole('switch', { name: "Copier dès que l'étape change" }))
  expect(invoke).not.toHaveBeenCalledWith('copy_text', expect.anything())
  await user.click(screen.getByRole('button', { name: /^5,-18/ }))
  expect(invoke).toHaveBeenLastCalledWith('copy_text', { text: '/travel 5,-18' })
  now = step(4, 7)
  vi.advanceTimersByTime(60_000)
  expect(await screen.findByText(/Étape 4 sur 9/)).toBeInTheDocument()
  expect(invoke).toHaveBeenLastCalledWith('copy_text', { text: '/travel 7,-18' })
  first.unmount()
  now = step(5, 9)
  vi.advanceTimersByTime(60_000)
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith('copy_text', { text: '/travel 9,-18' }))
  watch.unmount()
  vi.useRealTimers()
})
test('Ganymède introuvable : la raison est affichée', async () => {
  invoke.mockRejectedValue("Ganymède n'est pas installé à l'endroit habituel. Choisis son programme.")
  show(GanymedeModule)
  await user.click(screen.getByRole('button', { name: 'Ouvrir Ganymède' }))
  expect(await screen.findByText(/pas installé à l'endroit habituel/)).toBeInTheDocument()
  expect(screen.getByRole('button', { name: 'Autre programme' })).toBeInTheDocument()
})

test('version affichée, et mise à jour proposée sans s’imposer', async () => {
  const { rerender } = show(Launcher)
  await open('Mes modules')
  expect(screen.getByText('Version 0.1.3, à jour')).toBeInTheDocument()
  await open('Refermer')
  await rerender({ state: { ...sample(), update: { status: 'ready', version: '0.1.4', failedBefore: false } } })
  expect(screen.queryByText('Version 0.1.4 prête')).toBeNull()
  await open('Version 0.1.4 : mise à jour')
  expect(screen.getByText('Version 0.1.4 prête')).toBeInTheDocument()
  expect(screen.getByText("S'installe en quittant ModuloFus")).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Installer et redémarrer' }))
  expect(invoke).toHaveBeenCalledWith('update_install')
})
test('mise à jour au lancement : le choix des fenêtres laisse la place', () => {
  show(Launcher, (s) => { s.choosing = true; s.update = { status: 'installing', version: '0.1.4' } })
  expect(screen.getByText('Installation de la version 0.1.4, puis redémarrage')).toBeInTheDocument()
  expect(screen.queryByText('Quelles fenêtres sont tes personnages ?')).toBeNull()
})
test('une installation ratée ne tourne pas en boucle et le dit', async () => {
  show(Launcher, (s) => { s.update = { status: 'ready', version: '0.1.4', failedBefore: true } })
  await open('Version 0.1.4 : mise à jour')
  expect(screen.getByText('La dernière installation a échoué')).toBeInTheDocument()
  expect(screen.queryByText(/en quittant/)).toBeNull()
})
test('mises à jour manuelles', async () => {
  show(Settings, (s) => { s.update = { status: 'failed', reason: 'GitHub est injoignable (hors ligne).' } })
  expect(screen.getByText('GitHub est injoignable (hors ligne).')).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Vérifier' }))
  expect(invoke).toHaveBeenCalledWith('update_check')
  await user.click(screen.getByRole('switch', { name: 'Mises à jour automatiques' }))
  expect(invoke).toHaveBeenCalledWith('set_auto_update', { on: false })
})
test('nouveautés après une mise à jour', async () => {
  show(Launcher, (s) => { s.whatsNew = '- Mises à jour automatiques\n- Autre chose' })
  expect(screen.getByText('Nouveautés de la version 0.1.3')).toBeInTheDocument()
  expect(screen.getAllByRole('listitem').map((l) => l.textContent)).toEqual(['Mises à jour automatiques', 'Autre chose'])
  expect(screen.queryByRole('button', { name: 'Voir plus' }), 'tout est déjà là').toBeNull()
  await user.click(screen.getByRole('button', { name: 'Compris' }))
  expect(invoke).toHaveBeenCalledWith('dismiss_news')
})

test('changer un raccourci', async () => {
  invoke.mockImplementation(async (c) => (c === 'capture_trigger' ? { mouse: 'middle' } : undefined) as never)
  show(Settings)
  await user.click(screen.getByRole('button', { name: 'Fenêtre suivante : Souris 5' }))
  expect(invoke).toHaveBeenCalledWith('set_binding', { action: 'next', trigger: { mouse: 'middle' } })
})
test('raccourcis : la recherche d’abord, ceux qui servent ensuite, les autres repliés', async () => {
  const { container, rerender } = show(Settings)
  const names = (inside: boolean) => [...container.querySelectorAll('button.key')].filter((b) => !!b.closest('details') === inside).map((b) => b.getAttribute('aria-label'))
  expect(names(false)).toEqual(['Recherche globale : aucun', 'Fenêtre suivante : Souris 5', 'Fenêtre précédente : Souris 4', 'Couper le même clic : F8'])
  expect(names(true)).toEqual(['Premier personnage', 'Revenir au précédent affiché', "Fenêtre qui m'appelle", 'Kiwi-Bleu', 'Prune'].map((n) => `${n} : aucun`))
  expect(container.querySelector('details')!.open).toBe(false)
  // Une fois choisi, il rejoint les autres.
  const state = sample()
  state.settings.bindings.push([{ mouse: 'middle' }, { account: 'Prune' }])
  await rerender({ state })
  expect(names(false)).toContain('Prune : Molette')
})
test('Échap laisse le raccourci en place', async () => {
  invoke.mockResolvedValue(null as never)
  show(Settings)
  await user.click(screen.getByRole('button', { name: 'Fenêtre suivante : Souris 5' }))
  expect(invoke).not.toHaveBeenCalledWith('set_binding', expect.anything())
})
test('un raccourci refusé affiche la raison et garde l’ancien', async () => {
  invoke.mockImplementation(async (c) => {
    if (c === 'set_binding') throw 'Ce raccourci sert déjà à une autre action.'
    return { mouse: 'x1' } as never
  })
  show(Settings)
  await user.click(screen.getByRole('button', { name: 'Fenêtre suivante : Souris 5' }))
  expect(await screen.findByText('Ce raccourci sert déjà à une autre action.')).toBeInTheDocument()
  expect(screen.getByRole('button', { name: 'Fenêtre suivante : Souris 5' })).toBeInTheDocument()
})
test('un raccourci par personnage', async () => {
  invoke.mockImplementation(async (c) => (c === 'capture_trigger' ? { mouse: 'middle' } : undefined) as never)
  show(Settings)
  await user.click(screen.getByRole('button', { name: 'Prune : aucun' }))
  expect(invoke).toHaveBeenCalledWith('set_binding', { action: { account: 'Prune' }, trigger: { mouse: 'middle' } })
})
test('les raccourcis des absents restent visibles, et deux comptes du même nom ne cassent rien', async () => {
  show(Settings, (s) => {
    s.accounts[0].name = 'Prune'
    s.settings.bindings.push([{ mouse: 'middle' }, { account: 'Mangue' }])
  })
  expect(screen.getAllByRole('button', { name: 'Prune : aucun' })).toHaveLength(1)
  await user.click(screen.getByRole('button', { name: 'Retirer : Mangue' }))
  expect(invoke).toHaveBeenCalledWith('set_binding', { action: { account: 'Mangue' }, trigger: null })
})
test('module coupé : seul le raccourci de la recherche se change', () => {
  show(Settings, (s) => { s.settings.panels.windows.enabled = false })
  expect(screen.getByRole('button', { name: 'Fenêtre suivante : Souris 5' })).toBeDisabled()
  expect(screen.getByRole('button', { name: /^Recherche globale/ })).toBeEnabled()
  expect(screen.getByText('Active « Fenêtres & souris » pour les changer')).toBeInTheDocument()
})
test('la méthode du clic se choisit', async () => {
  show(Settings)
  await user.click(screen.getByRole('radio', { name: /Fenêtre par fenêtre/ }))
  expect(invoke).toHaveBeenCalledWith('set_click_method', { method: 'foreground' })
})
