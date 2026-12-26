<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount } from 'svelte'
  import { type AppState, backend, inTauri } from '../api'
  import SearchBox, { type Back } from './SearchBox.svelte'

  // Mêmes propriétés que les autres fenêtres.
  let { state: _ }: { state: AppState } = $props()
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
  {#key opened}<SearchBox {leave} />{/key}
  <p class="keys mut"><span><kbd>Entrée</kbd> ouvrir ou copier</span><span><kbd>Ctrl + Entrée</kbd> où trouver l'objet</span><span><kbd>Échap</kbd> fermer</span></p>
</main>

<style>
  .palette { padding: 14px; background: var(--bg); animation: drop .14s ease-out; --h: #5ccfb3; }
  .palette :global(input[type='search']) { height: 48px; padding: 0 14px; font-size: 20px; border-color: transparent; }
  .palette :global(input[type='search']:focus-visible) { outline: 2px solid var(--h); outline-offset: 0; }
  .palette :global(#results) { max-height: 430px; overflow-y: auto; }
  .keys { display: flex; gap: 18px; margin: 12px 2px 0; }
  kbd { padding: 1px 6px; font: inherit; font-size: 12px; color: var(--ink); background: var(--field); border-radius: 3px; }
  @keyframes drop { from { opacity: 0; transform: translateY(-8px) scale(.985); } }
</style>
