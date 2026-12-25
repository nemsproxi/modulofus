<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount } from 'svelte'
  import { inTauri, type AppState } from '../api'
  import type { Glance } from '../workshop'
  import GlanceView from './GlanceView.svelte'

  // Mêmes propriétés que les autres fenêtres.
  let { state: _ }: { state: AppState } = $props()
  const demo: Glance = { id: 0, name: 'Exemple', craftable: true, craft: 23960, craftEstimated: false, missing: 0, market: 41500, marketAt: Date.now() / 1000 - 7200, average: 42000, old: false }
  let glance = $state.raw<Glance | null>(inTauri ? null : demo)
  onMount(() => {
    const stop = inTauri ? getCurrentWindow().listen<Glance | null>('glance', (e) => (glance = e.payload)) : null
    return () => void stop?.then((f) => f())
  })
</script>

{#if glance}<GlanceView {glance} />{/if}
