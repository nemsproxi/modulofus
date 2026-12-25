<script lang="ts">
  import type { Component } from 'svelte'
  import type { AppState, ModuleId } from '../api'
  import { setPlace } from './shell.svelte'

  /** L'identifiant ne change pas : un autre onglet recrée ce composant. */
  let { id, state: app, embedded = false, select }: { id: ModuleId; state: AppState; embedded?: boolean; select?: (id: ModuleId) => void } = $props()
  type View = Component<{ state: AppState }>
  /** Chaque fenêtre ne charge que son module. */
  const views: Partial<Record<ModuleId, () => Promise<{ default: View }>>> = {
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
  let View = $state.raw<View | null>(null)
  // svelte-ignore state_referenced_locally
  setPlace({ id, embedded, select })
  // svelte-ignore state_referenced_locally
  void views[id]?.().then((m) => (View = m.default))
</script>

{#if View}<View state={app} />{/if}
