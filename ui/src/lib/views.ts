import type { Component } from 'svelte'
import type { AppState, ModuleId } from '../api'

export type View = Component<{ state: AppState }>
/** Chaque fenêtre ne charge que ses modules. La chasse au trésor est un site, sans vue ici. */
const loaders: Record<Exclude<ModuleId, 'hunt'>, () => Promise<{ default: View }>> = {
  windows: () => import('./WindowsModule.svelte'),
  craft: () => import('./CraftModule.svelte'),
  jobs: () => import('./JobsModule.svelte'),
  ganymede: () => import('./GanymedeModule.svelte'),
  travel: () => import('./TravelModule.svelte'),
  almanax: () => import('./AlmanaxModule.svelte'),
  archi: () => import('./ArchiModule.svelte'),
  loot: () => import('./LootModule.svelte'),
  session: () => import('./SessionModule.svelte'),
  notes: () => import('./NotesModule.svelte'),
  trades: () => import('./TradesModule.svelte'),
  search: () => import('./SearchModule.svelte'),
  screen: () => import('./ScreenModule.svelte'),
  network: () => import('./NetworkModule.svelte'),
  crush: () => import('./CrushModule.svelte'),
  ideas: () => import('./IdeasModule.svelte'),
  dungeons: () => import('./DungeonsModule.svelte'),
  quests: () => import('./QuestsModule.svelte'),
  harvest: () => import('./HarvestModule.svelte'),
  deals: () => import('./DealsModule.svelte'),
  turn: () => import('./TurnModule.svelte'),
  share: () => import('./ShareModule.svelte'),
  sell: () => import('./SellModule.svelte'),
  timers: () => import('./TimersModule.svelte'),
}
const loaded: Partial<Record<ModuleId, View>> = {}

/** Vue déjà chargée, à montrer sans attendre. */
export const ready = (id: ModuleId) => loaded[id] ?? null
export async function load(id: ModuleId): Promise<View | null> {
  if (id === 'hunt') return null
  return (loaded[id] ??= (await loaders[id]()).default)
}
