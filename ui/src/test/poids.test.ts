import { expect, test, vi } from 'vitest'

/** Données lourdes chargées par ce que toutes les fenêtres chargent. */
const loaded = vi.hoisted(() => new Set<string>())
for (const name of ['lieux', 'quetes', 'butin', 'recolte', 'donjons', 'almanax']) {
  vi.doMock(`../data/${name}.json`, async (original) => { loaded.add(name); return original() })
}

test('une fenêtre ne garde pas en mémoire des données dont elle ne se sert pas', async () => {
  await import('../App.svelte')
  await import('../lib/OverlayWindow.svelte')
  await import('../lib/Launcher.svelte')
  await import('../lib/GanymedeModule.svelte')
  expect([...loaded]).toEqual([])
  await import('../lib/LootModule.svelte')
  expect([...loaded]).toEqual(['butin'])
  // La recherche se contente des noms des quêtes.
  await import('../lib/Palette.svelte')
  expect(loaded.has('quetes')).toBe(false)
  const { quests, loot } = await import('virtual:noms')
  const all = (await import('../data/quetes.json')).default.quests as unknown as unknown[][]
  expect(quests).toEqual(all.map((q) => q.slice(0, 3)))
  expect(loot[0]).toHaveLength(2)
}, 30_000)
