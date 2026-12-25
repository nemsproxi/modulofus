import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import CopiedView from '../lib/CopiedView.svelte'
import SellModule from '../lib/SellModule.svelte'
import type { Copied } from '../workshop'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const now = Date.now() / 1000
const line = (more: Partial<Copied>): Copied => ({ name: 'Bave de Mol Usk', item: 1, lot: 1, lowest: 7875, advice: { put: 7874 }, at: now, ...more })
let recent: Copied[]
beforeEach(() => {
  recent = []
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'copy_status' ? recent : undefined)) as never)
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
  expect(plain()).toContain('Quantité pas lue avec certitude : rien n\'a été copié')
  expect(plain()).toContain('Le moins cher, 60, est anormalement bas : rien n\'a été copié')
  expect(screen.queryByRole('button', { name: /Vérifier|Appliquer/ }), 'le changement automatique viendra plus tard').toBeNull()
})
test('réglages : couper la copie, changer le minimum', async () => {
  show()
  await user.click(screen.getByRole('switch', { name: 'Copier le prix à chaque clic' }))
  expect(invoke).toHaveBeenCalledWith('set_copy_price', { on: false })
  const field = screen.getByLabelText('Jamais sous ce % du prix moyen')
  await user.clear(field)
  await user.type(field, '85{Enter}')
  expect(invoke).toHaveBeenCalledWith('set_price_floor', { percent: 85 })
})
test('sans l’écoute réseau, il le dit', () => {
  show(false)
  expect(plain()).toContain('Écoute réseau dans les réglages')
})
test('près de la souris : le prix et la quantité, ou pourquoi il n’y a rien', async () => {
  const { rerender } = render(CopiedView, { copied: line({ lot: 1000, advice: { put: 29_636 } }) })
  expect(plain()).toMatch(/29 636 copié ?lot de 1 000/)
  await rerender({ copied: line({ advice: 'noOffer', lowest: null }) })
  expect(plain()).toMatch(/Rien de copié ?Personne n'en vend dans cette quantité/)
})
