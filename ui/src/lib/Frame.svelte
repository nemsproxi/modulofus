<script lang="ts">
  import type { Snippet } from 'svelte'
  import { backend, sameAction, triggerName, type AppState } from '../api'

  let { title, state, pinned, children, actions }:
    { title: string; state: AppState; pinned: boolean; children: Snippet; actions?: Snippet } = $props()
  let stop = $derived(state.settings.bindings.find(([, a]) => sameAction(a, 'stopRepeat'))?.[0])
</script>

<header data-tauri-drag-region>
  <b data-tauri-drag-region>{title}</b>
  {@render actions?.()}
  <button aria-label="Garder par-dessus Dofus" title="Garder par-dessus Dofus" aria-pressed={pinned}
    onclick={() => backend.invoke('set_pinned', { on: !pinned })}>
    <svg viewBox="0 0 24 24"><path d="M9 3h6l-1 7 4 4H6l4-4zM12 14v7" /></svg>
  </button>
  <button aria-label="Masquer" title="Masquer" onclick={() => backend.invoke('hide_window')}>
    <svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18" /></svg>
  </button>
</header>
{#if state.repeat}
  <p class="live" role="status">Même clic partout actif{stop ? `, ${triggerName(stop)} pour couper` : ''}</p>
{/if}
{#if state.alarms.length}
  <p class="alarm" role="alert"><span>Terminé : {state.alarms.join(', ')}</span><button onclick={() => backend.invoke('dismiss_alarms')}>Vu</button></p>
{/if}
<main>{@render children()}</main>

<style>
  header { display: flex; align-items: center; height: 36px; padding: 0 4px 0 12px; background: var(--bar); border: 1px solid var(--edge); border-bottom: 0; }
  b { flex: 1; font-weight: 650; line-height: 34px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  header :global(button) { width: 30px; height: 30px; display: grid; place-items: center; border-radius: 4px; opacity: .6; }
  header :global(button:hover) { background: #ffffff1c; opacity: 1; }
  header :global(button[aria-pressed='true']) { opacity: 1; color: var(--ac); }
  header :global(svg) { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  header button[aria-pressed='true'] svg { fill: currentColor; }
  main { padding: 6px 12px 10px; border: 1px solid var(--edge); border-top: 0; max-height: 680px; overflow-y: auto; }
  .alarm { display: flex; justify-content: space-between; gap: 8px; margin: 0; padding: 7px 12px; background: var(--ac); color: var(--ac-ink); font-weight: 700; }
  .alarm button { text-decoration: underline; }
  .live { margin: 0; padding: 7px 12px; background: #ff563c; color: #1d0500; font-weight: 700; }
</style>
