import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import NotesModule from '../lib/NotesModule.svelte'
import TimersModule from '../lib/TimersModule.svelte'
import { isDone, left, parseDuration, type Task } from '../lib/desk'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const task = (more: Partial<Task>): Task => ({ id: 1, text: 'Almanax', repeat: 'daily', doneOn: null, ...more })
let content: Record<string, unknown>
beforeEach(() => {
  content = { notes: 'Rendez-vous 21 h', tasks: [task({}), task({ id: 2, text: 'Percepteur', repeat: 'never', doneOn: '2020-01-01' })], timers: [] }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'desk_get' ? structuredClone(content) : undefined)) as never)
})

test('une tâche se décoche chaque jour, ou chaque lundi', () => {
  // Le 25 décembre 2026 est un vendredi ; le 21 est le lundi de cette semaine.
  const friday = new Date(2026, 11, 25, 9)
  expect(isDone(task({ doneOn: '2026-12-25' }), friday)).toBe(true)
  expect(isDone(task({ doneOn: '2026-12-24' }), friday)).toBe(false)
  expect(isDone(task({ repeat: 'weekly', doneOn: '2026-12-21' }), friday)).toBe(true)
  expect(isDone(task({ repeat: 'weekly', doneOn: '2026-12-20' }), friday)).toBe(false)
  expect(isDone(task({ repeat: 'never', doneOn: '2020-01-01' }), friday)).toBe(true)
  expect(isDone(task({}), friday)).toBe(false)
})
test('les durées se tapent simplement', () => {
  const cases: [string, number | null][] = [['45', 2700], ['1h30', 5400], ['2h', 7200], ['90s', 90], ['1 h 5 min', 3900], ['10min', 600], ['', null], ['demain', null], ['0', null], ['1h30s', 3630], ['1h45s', 3645], ['5min30s', 330], ['1:30', 5400], ['1,5h', 5400], ['0h', null]]
  for (const [text, s] of cases) expect(parseDuration(text), text).toBe(s)
  expect([left(59), left(61), left(3700), left(90_000)]).toEqual(['0:59', '1:01', '1:01:40', '1 j 1 h'])
})
test('cocher, ajouter et retirer une tâche', async () => {
  render(NotesModule, { state: sample() })
  const now = new Date()
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`
  await user.click(await screen.findByRole('checkbox', { name: 'Almanax' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { done: { id: 1, day: today } } })
  await user.click(screen.getByRole('checkbox', { name: 'Percepteur' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { done: { id: 2, day: null } } })
  expect(screen.queryByLabelText('Répéter'), 'seulement une fois la tâche écrite').toBeNull()
  await user.type(screen.getByLabelText('Nouvelle tâche'), 'Avis de recherche')
  await user.selectOptions(screen.getByLabelText('Répéter'), 'weekly')
  await user.click(screen.getByRole('button', { name: 'Ajouter' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { addTask: { text: 'Avis de recherche', repeat: 'weekly' } } })
  await user.click(screen.getByRole('button', { name: 'Retirer : Almanax' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { removeTask: 1 } })
})
test('les notes s’enregistrent toutes seules', async () => {
  render(NotesModule, { state: sample() })
  const area = await screen.findByLabelText('Notes')
  expect(area).toHaveValue('Rendez-vous 21 h')
  await user.type(area, ' !')
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('desk_change', { change: { notes: 'Rendez-vous 21 h !' } }), 2000)
})
test('lancer un minuteur, voir le temps restant et le terminer', async () => {
  const now = Math.floor(Date.now() / 1000)
  content.timers = [{ id: 5, text: 'Enclos', seconds: 3600, endsAt: now + 125, rang: false }, { id: 6, text: 'Four', seconds: 60, endsAt: null, rang: true }]
  render(TimersModule, { state: sample() })
  expect(await screen.findByText(/^2:0[3-5]$/)).toBeInTheDocument()
  expect(screen.getByText('Terminé')).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Arrêter : Enclos' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { stop: 5 } })
  await user.click(screen.getByRole('button', { name: 'Relancer : Four' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { start: 6 } })
  await user.type(screen.getByLabelText('Nom'), 'Récolte')
  await user.type(screen.getByLabelText('Durée'), '1h30{Enter}')
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { addTimer: { text: 'Récolte', seconds: 5400 } } })
})
test('durées courantes : un clic suffit, avec le nom déjà tapé', async () => {
  render(TimersModule, { state: sample() })
  await user.type(await screen.findByLabelText('Nom'), 'Enclos')
  await user.click(screen.getByRole('button', { name: '30 min' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { addTimer: { text: 'Enclos', seconds: 1800 } } })
  await user.type(screen.getByLabelText('Durée'), '5')
  expect(screen.queryByRole('button', { name: '30 min' }), 'une durée tapée se lance avec « Lancer »').toBeNull()
  await user.click(screen.getByRole('button', { name: 'Lancer' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { addTimer: { text: 'Minuteur', seconds: 300 } } })
})
test('une saisie refusée n’est pas perdue', async () => {
  invoke.mockImplementation((async (c: string) => { if (c === 'desk_change') throw 'Choisis une durée entre 1 seconde et 30 jours.'; return content }) as never)
  render(TimersModule, { state: sample() })
  await user.type(await screen.findByLabelText('Nom'), 'Vacances')
  await user.type(screen.getByLabelText('Durée'), '900h{Enter}')
  expect(await screen.findByText(/30 jours/)).toBeInTheDocument()
  expect(screen.getByLabelText('Nom')).toHaveValue('Vacances')
})
test('durée illisible', async () => {
  render(TimersModule, { state: sample() })
  await user.type(await screen.findByLabelText('Nom'), 'x')
  await user.type(screen.getByLabelText('Durée'), 'bientôt{Enter}')
  expect(screen.getByText('Durée illisible. Exemples : 45 (minutes), 1h30, 90s')).toBeInTheDocument()
  expect(invoke).not.toHaveBeenCalledWith('desk_change', expect.anything())
})
test('un minuteur terminé s’affiche dans toutes les fenêtres', async () => {
  render(NotesModule, { state: { ...sample(), alarms: ['Enclos', 'Four'] } })
  expect(screen.getByText('Terminé : Enclos, Four')).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Vu' }))
  expect(invoke).toHaveBeenCalledWith('dismiss_alarms')
})
test('sans réponse du moteur, les notes restent vides sans planter', async () => {
  invoke.mockImplementation((async () => null) as never)
  render(NotesModule, { state: sample() })
  await new Promise((r) => setTimeout(r)) // un refus non rattrapé ferait échouer la suite
  expect(invoke).toHaveBeenCalledWith('desk_get')
})
