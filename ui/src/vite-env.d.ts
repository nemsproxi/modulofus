/// <reference types="vite/client" />
declare module '*.svelte' {
  import type { Component } from 'svelte'
  const component: Component<Record<string, unknown>>
  export default component
}
/** Fabriqué par `vite.config.ts`. */
declare module 'virtual:noms' {
  /** Numéro, nom, niveau. */
  export const quests: [number, string, number][]
  /** Numéro et nom. */
  export const loot: [number, string][]
}
