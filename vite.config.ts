import { svelte } from '@sveltejs/vite-plugin-svelte'
import { svelteTesting } from '@testing-library/svelte/vite'
import { readFileSync } from 'node:fs'
import { defineConfig } from 'vitest/config'

/** Seulement les noms des quêtes et des objets de butin : la recherche n'a pas à garder tout leur contenu en mémoire. */
const names = {
  name: 'noms',
  resolveId: (id: string) => (id === 'virtual:noms' ? `\0${id}` : undefined),
  load(id: string) {
    if (id !== '\0virtual:noms') return
    const read = (file: string) => JSON.parse(readFileSync(new URL(`ui/src/data/${file}.json`, import.meta.url), 'utf8'))
    const first = (list: unknown[][], count: number) => JSON.stringify(list.map((row) => row.slice(0, count)))
    return `export const quests = ${first(read('quetes').quests, 3)}\nexport const loot = ${first(read('butin').items, 2)}`
  },
}

export default defineConfig({
  root: 'ui',
  plugins: [svelte(), svelteTesting(), names],
  build: { outDir: '../dist', emptyOutDir: true },
  server: { port: 1420, strictPort: true },
  test: { environment: 'jsdom', globals: true, setupFiles: 'src/test/setup.ts', css: { include: /theme\.css/ } },
})
