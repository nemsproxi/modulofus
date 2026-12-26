<script lang="ts">
  import { type Snippet, tick, untrack } from 'svelte'
  import { backend, sameAction, triggerName, type AppState } from '../api'
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import { placeOf } from './modules'
  import { FOLDED, getPlace, shell } from './shell.svelte'

  /** `help` : ce qu'il faut savoir une fois, derrière le « ? ». `more` : ce qui ne sert que là. */
  let { title, state: app, pinned, help = '', more, children }: { title: string; state: AppState; pinned: boolean; help?: string; more?: Snippet; children: Snippet } = $props()
  let asked = $state(false)
  const place = getPlace()
  const pane = place && placeOf(place.id)?.pane
  let name = $derived(pane?.name ?? title)
  let stop = $derived(app.settings.bindings.find(([, a]) => sameAction(a, 'stopRepeat'))?.[0])
  const key = `replie-${pane?.id}`
  let folded = $state(untrack(() => { try { return !!pane && localStorage.getItem(key) === '1' } catch { return false } }))
  // Une alarme se montre même repliée.
  let closed = $derived(folded && !app.alarms.length)
  $effect(() => { if (!place?.embedded) [shell.width, shell.folded] = [closed ? FOLDED : null, closed] })
  function keep(on: boolean) {
    folded = on
    try { localStorage.setItem(key, on ? '1' : '0') } catch { /* sans gravité */ }
  }
  let body = $state<HTMLElement>()
  $effect(() => {
    if (!shell.called || place?.embedded) return
    shell.called = false
    if (untrack(() => folded)) {
      keep(false)
      // Le champ n'a pas pu prendre le clavier tant qu'il était caché.
      void tick().then(() => body?.querySelector<HTMLElement>('[data-first]')?.focus())
    }
  })
</script>

{#snippet mark(style: string)}
  <button class={style} aria-label="Aide" title="Aide" aria-expanded={asked} onclick={() => (asked = !asked)}><Icon name="help" /></button>
{/snippet}
{#snippet about()}<p class="help" role="note">{help}{#if more}<br />{@render more()}{/if}</p>{/snippet}
{#if place?.embedded}<div class="inside">{@render children()}
    {#if help}{@render mark('ask')}{#if asked}{@render about()}{/if}{/if}</div>
{:else}
  <div class="win">
    <!-- La tranche déplace la fenêtre ; son icône la replie. -->
    <header class={['spine', { tall: help && !closed }]} data-tauri-drag-region>
      <button class="tool" aria-expanded={!closed} aria-label={closed ? `Déplier ${name}` : `Replier ${name}`} title={closed ? 'Déplier' : 'Replier'} onclick={() => keep(!closed)}><Icon name={(place?.id ?? 'grid') as IconName} /></button>
      <b data-tauri-drag-region>{name}</b>
      {#if help && !closed}{@render mark('tool')}{/if}
      <button class="tool pin" aria-label="Garder par-dessus Dofus" title="Garder par-dessus Dofus" aria-pressed={pinned} onclick={() => backend.invoke('set_pinned', { on: !pinned })}><Icon name="pin" /></button>
      <button class="tool" aria-label="Masquer" title="Masquer" onclick={() => backend.invoke('hide_window')}><Icon name="close" /></button>
    </header>
    <!-- Repliée, la fenêtre garde ce qui était en cours. -->
    <div class="body" hidden={closed} bind:this={body}>
      {#if app.repeat}
        <p class="live" role="status">Même clic partout actif{stop ? `, ${triggerName(stop)} pour couper` : ''}</p>
      {/if}
      {#if app.alarms.length}
        <p class="alarm" role="alert"><span>Terminé : {app.alarms.join(', ')}</span><button onclick={() => backend.invoke('dismiss_alarms')}>Vu</button></p>
      {/if}
      {#if pane?.tabs}
        <div class="seg" role="tablist" aria-label={name}>
          {#each pane.tabs as t (t.id)}<button role="tab" aria-selected={t.id === place!.id} onclick={() => place!.select?.(t.id)}>{t.name}</button>{/each}
        </div>
      {/if}
      {#if help && asked}{@render about()}{/if}
      <main>{@render children()}</main>
    </div>
  </div>
{/if}

<style>
  .win { display: flex; align-items: stretch; border: 1px solid var(--frame); background: var(--bg); }
  .spine { flex: none; display: flex; flex-direction: column; align-items: center; width: 36px; min-height: 236px; background: var(--h); color: var(--hink); }
  .spine b { flex: 1; width: 100%; padding-top: 6px; writing-mode: vertical-rl; line-height: 36px; font-size: 16px; font-weight: 600; white-space: nowrap; }
  .tall { min-height: 270px; }
  .tool[aria-label='Aide'][aria-expanded='true'] { background: var(--hink); color: var(--h); }
  .help { margin: 10px 12px 2px; padding: 9px 12px; background: var(--lift); line-height: 1.45; animation: arrive .16s ease-out; }
  .inside .help { margin: 4px 0 0; }
  .ask { display: grid; place-items: center; width: 28px; height: 28px; margin-top: 4px; background: var(--field); color: var(--mut); }
  .ask:hover, .ask[aria-expanded='true'] { color: var(--ink); background: var(--lift); }
  .ask :global(.ic) { width: 16px; height: 16px; }
  .tool { width: 36px; height: 34px; display: grid; place-items: center; }
  .tool:hover { background: #0002; }
  .tool:focus-visible { outline-color: var(--hink); outline-offset: -3px; }
  .tool :global(.ic) { width: 17px; height: 17px; }
  .pin[aria-pressed='true'] :global(.ic) { fill: currentColor; }
  .body { flex: 1; }
  main { padding: 8px 12px 12px; max-height: 690px; overflow-y: auto; animation: come .16s ease-out; }
  .seg { display: flex; gap: 2px; padding: 12px 12px 2px; }
  .seg button { flex: 1 1 auto; padding: 5px 6px; text-align: center; background: var(--field); color: var(--mut); white-space: nowrap; transition: background .14s, color .14s; }
  .seg button:hover { color: var(--ink); }
  .seg button[aria-selected='true'] { background: var(--h); color: var(--hink); font-weight: 600; }
  .alarm { display: flex; justify-content: space-between; gap: 8px; margin: 0; padding: 7px 12px; background: var(--ink); color: var(--bg); font-weight: 700; }
  .alarm button { text-decoration: underline; }
  .live { margin: 0; padding: 7px 12px; background: #ff563c; color: #1d0500; font-weight: 700; }
  .inside { padding: 2px 0 10px; }
  @keyframes come { from { opacity: 0; transform: translateX(-8px); } }
</style>
