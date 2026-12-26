import { svelte } from '@sveltejs/vite-plugin-svelte'
import { svelteTesting } from '@testing-library/svelte/vite'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  root: 'ui',
  plugins: [svelte(), svelteTesting()],
  build: { outDir: '../dist', emptyOutDir: true },
  server: { port: 1420, strictPort: true },
  test: { environment: 'jsdom', globals: true, setupFiles: 'src/test/setup.ts', css: { include: /theme\.css/ } },
})
