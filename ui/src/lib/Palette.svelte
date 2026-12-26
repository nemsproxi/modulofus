<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount } from 'svelte'
  import { type AppState, backend, inTauri } from '../api'
  import SearchBox, { type Back } from './SearchBox.svelte'

  let { state: app }: { state: AppState } = $props()
  /** Chaque ouverture repart d'un champ vide, avec le clavier dedans. */
  let opened = $state(0)
  onMount(() => {
    const stop = inTauri ? getCurrentWindow().listen('opened', () => (opened += 1)) : null
    return () => void stop?.then((f) => f())
  })
  const leave = (to: Back) => backend.invoke('close_palette', { to })
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape') void leave('before') }} />
<main class="palette">
  {#key opened}<SearchBox state={app} {leave} />{/key}
</main>

<style>
  .palette { padding: 14px; background: var(--bg); animation: drop .14s ease-out; --h: #5ccfb3; }
  .palette :global(input[type='search']) { height: 48px; padding: 0 14px; font-size: 20px; border-color: transparent; }
  .palette :global(input[type='search']:focus-visible) { outline: 2px solid var(--h); outline-offset: 0; }
  .palette :global(#results) { max-height: 430px; overflow-y: auto; }
  @keyframes drop { from { opacity: 0; transform: translateY(-8px) scale(.985); } }
</style>
