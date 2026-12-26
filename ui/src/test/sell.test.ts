import { cleanup, render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample, type AppState } from '../api'
import CopiedView from '../lib/CopiedView.svelte'
import SellModule from '../lib/SellModule.svelte'
import type { Copied, SalesReview, ToReview } from '../workshop'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const now = Date.now() / 1000
const line = (more: Partial<Copied>): Copied => ({ name: 'Bave de Mol Usk', item: 1, lot: 1, lowest: 7875, advice: { put: 7874 }, standing: null, demand: null, at: now, ...more })
let recent: Copied[]
let review: SalesReview | undefined
beforeEach(() => {
  recent = []
  review = undefined
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'copy_status' ? recent : c === 'sales_review' ? review : c === 'diagnostic' ? 'copie : 1 réussie sur 2' : undefined)) as never)
})
const plain = () => document.body.textContent!.replace(/\s/g, ' ')
function show(network = true) {
  const state = sample()
  state.settings.panels.network.enabled = network
  return render(SellModule, { state })
}

test('les derniers prix copiés, avec leur quantité, et la raison quand rien ne l’est', async () => {
  recent = [line({}), line({ lot: 100, lowest: 650_000, advice: { put: 649_999 } }), line({ item: 2, name: 'Fer', lot: null, lowest: null, advice: null }), line({ item: 3, name: 'Orge', lot: 10, lowest: 60, advice: { tooLow: 59 } })]
  show()
  await user.click(await screen.findByRole('button', { name: /649.999, Bave de Mol Usk, lot de 100/ }))
  expect(await navigator.clipboard.readText()).toBe('649999')
  expect(plain(), 'chaque quantité reste sous les yeux').toMatch(/Bave de Mol Usk ?à l'unité.*Bave de Mol Usk ×100.*Fer ?Quantité pas lue ?rien ?Orge ×10 ?60, anormalement bas ?rien/)
  expect(screen.queryByRole('button', { name: /Vérifier|Appliquer/ }), 'le changement automatique viendra plus tard').toBeNull()
})
test('réglages : couper la copie, changer le minimum', async () => {
  show()
  await user.click(screen.getByRole('switch', { name: 'Copier le prix à chaque clic' }))
  expect(invoke).toHaveBeenCalledWith('set_copy_price', { on: false })
  const field = screen.getByLabelText('Alerte sous ce % du prix moyen')
  await user.clear(field)
  await user.type(field, '85{Enter}')
  expect(invoke).toHaveBeenCalledWith('set_price_floor', { percent: 85 })
})
test('le journal des copies se prend derrière le « ? »', async () => {
  show()
  expect(screen.queryByRole('button', { name: 'Copier le journal' })).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Aide' }))
  await user.click(screen.getByRole('button', { name: 'Copier le journal' }))
  expect(await navigator.clipboard.readText()).toBe('copie : 1 réussie sur 2')
  expect(plain()).toContain("Envoie-le à la personne qui t'a donné ModuloFus")
})
test('rien de copié : il dit quoi faire', async () => {
  show()
  expect(await screen.findByText('Clique sur un objet à vendre')).toBeInTheDocument()
})
test('personnages pas encore confirmés : il le dit, avec le bouton', async () => {
  const mango = { id: 9, title: 'Mangue - Iop - 3.8.4.9', name: 'Mangue', process: 'Dofus.exe', suggested: true }
  const state = (more: Partial<AppState>): AppState => ({ ...sample(), ...more })
  const { rerender } = render(SellModule, { state: state({ choosing: true, candidates: [mango] }) })
  expect(plain()).toContain('Personnages à confirmer')
  expect(screen.queryByText('Clique sur un objet à vendre'), 'ce serait faux').toBeNull()
  await user.click(screen.getByRole('button', { name: 'Choisir mes personnages' }))
  expect(invoke).toHaveBeenCalledWith('start_choice')
  await rerender({ state: state({ accounts: [], newWindows: 2 }) })
  expect(plain(), 'question passée, et personne n’est suivi').toContain('Personnages à confirmer')
  for (const more of [{ newWindows: 1 }, { choosing: true }]) {
    await rerender({ state: state(more) })
    expect(plain()).not.toContain('Personnages à confirmer')
  }
})
test('sans l’écoute réseau, il le dit, et un clic l’active', async () => {
  show(false)
  expect(plain()).toContain('Ankama peut y voir une infraction')
  await user.click(screen.getByRole('button', { name: "Activer l'écoute réseau" }))
  expect(invoke).toHaveBeenCalledWith('set_enabled', { id: 'network', on: true })
})
test('près de la souris : le prix et la quantité, ou pourquoi il n’y a rien', async () => {
  const { rerender } = render(CopiedView, { copied: line({ lot: 1000, advice: { put: 29_636 } }) })
  const tone = (name: string) => expect(document.querySelector('.notice'), name).toHaveClass(name)
  expect(plain()).toMatch(/29 636 ?×1 000 ?Copié/)
  tone('ok')
  for (const [advice, text] of [[{ low: 30 }, 'Bien sous le prix moyen'], [{ blind: 30 }, 'Prix moyen inconnu'], [{ alone: 30 }, 'Personne n\'en vend, estimé']] as const) {
    await rerender({ copied: line({ advice }) })
    expect(screen.getByText(text)).toBeInTheDocument()
    expect(document.body).toHaveTextContent(/30 ?×/)
    tone('doubt')
  }
  // Un équipement : le moins cher a peut-être de mauvais jets. Ça peut coûter plus que tout le reste.
  for (const more of [{}, { advice: { low: 30 } }, { standing: behind({}) }] as Partial<Copied>[]) {
    await rerender({ copied: line({ equipment: true, advice: { put: 30 }, ...more }) })
    expect(plain()).toMatch(/30 ?×1 ?Regarde ses jets$/)
    tone('doubt')
  }
  await rerender({ copied: line({ equipment: true, standing: 'best' }) })
  expect(plain(), 'son propre prix ne le brade pas').not.toContain('jets')
  await rerender({ copied: line({ equipment: true, advice: { tooLow: 9 }, lowest: 10 }) })
  expect(plain()).toMatch(/Bien trop bas/)
  await rerender({ copied: line({ advice: null, lot: null, unknown: true, name: 'Chcvcux' }) })
  expect(plain()).toMatch(/Objet pas reconnu ?Chcvcux/)
  tone('no')
  await rerender({ copied: line({ advice: 'noOffer', lowest: null }) })
  expect(plain()).toMatch(/Personne n'en vend ?Rien de copié$/)
  // Un prix écarté ne doit pas se lire comme un prix copié.
  for (const [advice, text] of [[{ tooLow: 9 }, /Bien trop bas ?10, pas copié/], [{ tooHigh: 9 }, /Bien trop haut ?10, pas copié/], [{ unchecked: 9 }, /Prix moyen inconnu ?10, pas copié/]] as const) {
    await rerender({ copied: line({ advice, lowest: 10 }) })
    expect(plain()).toMatch(text)
    tone('no')
  }
})

test('de bien meilleurs jets que le moins cher : leur prix est dit, et ce qui est copié ne change pas', async () => {
  const fair = { price: 45_000, sure: true, better: 3, worse: 12, at: now }
  const { rerender } = render(CopiedView, { copied: line({ advice: { put: 29_999 }, fair }) })
  expect(plain()).toMatch(/29 999 ?×1 ?Jets égaux : 45 000$/)
  expect(document.querySelector('.notice'), 'à regarder avant de coller').toHaveClass('doubt')
  await rerender({ copied: line({ advice: { put: 29_999 }, standing: 'best', fair: null }) })
  expect(plain()).not.toContain('Jets')
  cleanup()
  recent = [line({ item: 2, name: 'Gelano', advice: { put: 29_999 }, fair }), line({ advice: { put: 29_999 }, fair })]
  show()
  await user.click(await screen.findByRole('button', { name: /Copier 29.999, Gelano/ }))
  expect(await navigator.clipboard.readText()).toBe('29999')
  await user.click(screen.getByTitle('3 annonces aussi bonnes, 12 moins bonnes. Copier ce prix'))
  expect(await navigator.clipboard.readText()).toBe('45000')
  expect(plain()).toMatch(/Juste avant ?Bave de Mol Usk ×1 ?Jets égaux : 45 000 ?29 999/)
})

test('ventes à revoir : la raison, et le prix à mettre quand il est sûr', async () => {
  const item = (name: string, equipment = false) => ({ id: name.length, name, level: 1, kind: '', icon: 1, equipment, craftable: false })
  const sale = (more: Partial<ToReview>): ToReview => ({ item: item('Fer'), lot: 100, price: 5000, count: 1, sellers: ['Prune'], rival: null, slow: null, endsIn: null, above: null, put: null, tooLow: false, ...more })
  const rival = { lot: 100, price: 4700, at: now - 3700, shared: false }
  review = { more: 0, unseen: 2, lines: [
    sale({ count: 2, rival, put: 4699 }),
    sale({ item: item('Orge'), rival: { ...rival, shared: true } }),
    sale({ item: item('Gelano', true), lot: 1, rival: { ...rival, lot: 1 }, endsIn: 0 }),
    sale({ item: item('Bois de Frêne'), slow: 9, above: 60, put: 3000, endsIn: -1 }),
  ] }
  // Les ventes sont déjà connues : rien n'exige l'écoute réseau à ce moment-là.
  show(false)
  await user.click(await screen.findByRole('button', { name: /4.699, Fer, 2 lots de 100/ }))
  expect(await navigator.clipboard.readText()).toBe('4699')
  // Sans ouvrir : la raison, et ce dont il faut se méfier.
  expect(plain()).toMatch(/Fer ?×100 ?Moins cher : 4 700 .*Orge ?×100 ?Moins cher, vu par un autre : 4 700 .*Gelano ?jets \?/)
  await user.click(screen.getByRole('button', { name: /^Fer/ }))
  expect(plain()).toMatch(/En vente2 lots de 100 à 5 000 ?ParPrune ?Moins cher4 700, vu il y a 1 h/)
  await user.click(screen.getByRole('button', { name: /^Orge/ }))
  expect(plain()).toContain('4 700, vu par un autre joueur il y a 1 h')
  expect(screen.queryByRole('button', { name: /Copier .*, Orge/ })).toBeNull()
  await user.click(screen.getByRole('button', { name: /^Gelano/ }))
  expect(plain()).toMatch(/À vérifiercompare les jets ?RetourAujourd'hui/)
  await user.click(screen.getByRole('button', { name: /^Bois de Frêne/ }))
  expect(plain()).toMatch(/Invendudepuis 9 jours ?Prix moyen60 % au-dessus ?RetourSans doute revenu/)
  expect(plain()).toContain('2 à rouvrir en HDV')
})
test('aucune vente à revoir : rien ne s’affiche', async () => {
  review = { more: 0, unseen: 0, lines: [] }
  show()
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith('sales_review'))
  expect(plain()).not.toContain('Ventes à revoir')
})
const behind = (more: object) => ({ behind: { mine: 7900, gap: 25, fee: 158, days: 0, wait: true, ...more } })
test('déjà en vente : la taxe du changement, et le conseil d’attendre ou non', async () => {
  recent = [
    line({ item: 1, advice: { put: 7875 }, standing: 'best' }),
    line({ item: 2, standing: behind({}) }),
    line({ item: 3, standing: behind({ days: 3, wait: false }) }),
    line({ item: 4, standing: behind({ mine: 9000, gap: 1125, wait: false }) }),
  ]
  show()
  await screen.findAllByRole('button', { name: /Bave de Mol Usk/ })
  const text = plain()
  expect(text).toMatch(/Tu es le moins cher.*Attends : écart 25, taxe 158.*Invendu depuis 3 j, taxe 158.*À changer, taxe 158/)
  expect(screen.getByTitle(/^Le tien est à 7\s900, 25 de trop. Changer coûte 158 de taxe : attends ton tour$/)).toBeInTheDocument()
  expect(screen.getAllByRole('button', { name: /Copier 7.87[45], / }), 'le prix reste copié').toHaveLength(4)
  expect(document.querySelector('.last')).toHaveClass('held')
})
test('un équipement : ses jets à regarder, sur le dernier et sur ceux d’avant', async () => {
  recent = [line({ item: 1, equipment: true }), line({ item: 2, equipment: true }), line({ item: 3 })]
  show()
  await screen.findAllByRole('button', { name: /Bave de Mol Usk/ })
  expect(screen.getAllByText('Regarde ses jets')).toHaveLength(2)
})
test('un lot qui part mal d’habitude est dit, un lot inconnu non', async () => {
  recent = [line({ lot: 100, demand: { lot: 100, sold: 1, unsold: 2, waiting: 1, half: null, verdict: 'slow' } })]
  const { unmount } = show()
  expect(await screen.findByTitle('Se vend mal par 100 : 1 vendu, 3 invendus')).toHaveTextContent("D'habitude, part mal")
  unmount()
  recent = [line({ demand: { lot: 1, sold: 2, unsold: 0, waiting: 0, half: null, verdict: 'unsure' } })]
  show()
  await screen.findByRole('button', { name: /Bave de Mol Usk/ })
  expect(plain()).not.toContain("D'habitude")
})
test('près de la souris, le conseil tient en deux lignes avec la quantité', async () => {
  const { rerender } = render(CopiedView, { copied: line({ lot: 100, standing: behind({}) }) })
  const held = () => expect(document.querySelector('.notice'), 'ni la couleur ni la coche de « Copié »').toHaveClass('hold')
  expect(plain()).toMatch(/Attends ?7 874 ?écart 25, taxe 158/)
  held()
  await rerender({ copied: line({ standing: behind({ gap: 200_000, fee: 2_600_000 }) }) })
  expect(plain()).toMatch(/Attends ?7 874 ?écart 200 k, taxe 2,6 M/)
  await rerender({ copied: line({ advice: { put: 7875 }, standing: 'best' }) })
  expect(plain()).toMatch(/Rien à changer ?Tu es le moins cher : 7 875/)
  held()
  // Un prix trop bas peut coûter plus que la taxe ; un prix trop haut, non.
  await rerender({ copied: line({ advice: { low: 7874 }, standing: behind({}) }) })
  expect(plain()).toContain('Bien sous le prix moyen')
  await rerender({ copied: line({ advice: { high: 7874 }, standing: behind({}) }) })
  held()
  await rerender({ copied: line({ standing: behind({ gap: 1125, wait: false }) }) })
  expect(plain()).toMatch(/7 874 ?×1 ?À changer, taxe 158/)
  expect(document.querySelector('.notice')).toHaveClass('ok')
})
