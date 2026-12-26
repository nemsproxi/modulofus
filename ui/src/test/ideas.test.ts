import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import IdeasModule from '../lib/IdeasModule.svelte'
import demo from './demo.json'

const user = userEvent.setup()
let replies: Record<string, unknown>
const invoke = vi.spyOn(backend, 'invoke')
beforeEach(() => {
  localStorage.clear()
  replies = structuredClone(demo) as Record<string, unknown>
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => replies[c]) as never)
})
const idea = demo.craft_ideas.find((i) => i.item.name === 'Anneau Ouroboulos')!
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')

test('une idée : gain, dépense, fiche et courses', async () => {
  render(IdeasModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Anneau Ouroboulos' }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: idea.outlet === 'crush' ? 'crush' : 'craft', target: String(idea.item.id) })
  expect(plain()).toMatch(/Achète pour [\d ]+/)
  expect(plain(), 'l’âge du coefficient').toMatch(/Bijoutier niv. 80, coefficient 213 % il y a /)
  await user.click(screen.getByRole('button', { name: 'Ajouter aux courses : Anneau Ouroboulos' }))
  expect(invoke).toHaveBeenCalledWith('craft_add_basket', { items: [[idea.item.id, 1]] })
})
test('les filtres sont envoyés et retenus', async () => {
  const { unmount } = render(IdeasModule, { state: sample() })
  await user.click(screen.getByRole('checkbox', { name: 'Faisable avec mon stock' }))
  await user.type(screen.getByLabelText('Dépense maximale par objet'), '50k{Enter}')
  const filter = { sort: 'profit', ready: true, budget: 50_000, real: false }
  expect(invoke).toHaveBeenLastCalledWith('craft_ideas', { filter })
  unmount()
  invoke.mockClear()
  render(IdeasModule, { state: sample() })
  expect(invoke).toHaveBeenCalledWith('craft_ideas', { filter })
})
test('ce qui part d’abord : l’ordre est demandé au moteur, et le manque de ventes est dit', async () => {
  const slow = { lot: 1, sold: 0, unsold: 2, waiting: 1, half: null, verdict: 'slow' }
  replies.craft_ideas = demo.craft_ideas.map((i) => ({ ...i, demand: i === idea ? { ...slow, verdict: 'unsure' } : null }))
  render(IdeasModule, { state: sample() })
  await screen.findByRole('button', { name: 'Anneau Ouroboulos' })
  expect(plain()).not.toMatch(/invendu|pas encore vendu assez/)
  await user.click(screen.getByRole('radio', { name: 'Ce qui part' }))
  expect(invoke).toHaveBeenLastCalledWith('craft_ideas', { filter: { sort: 'selling', ready: false, budget: null, real: false } })
  expect(plain()).toContain("Tu n'as pas encore vendu assez de ces objets")
  replies.craft_ideas = [{ ...idea, demand: slow }]
  await user.click(screen.getByRole('radio', { name: 'Bénéfice' }))
  expect(await screen.findByText('Se vend mal : aucun vendu, 3 invendus')).toBeInTheDocument()
})
test('aucune idée : la raison dépend des filtres', async () => {
  replies.craft_ideas = []
  render(IdeasModule, { state: sample() })
  expect(await screen.findByText(/Pas encore assez de prix/)).toBeInTheDocument()
  await user.click(screen.getByRole('checkbox', { name: 'Prix HDV vus seulement' }))
  expect(await screen.findByText('Aucun craft rentable avec ces filtres.')).toBeInTheDocument()
})
