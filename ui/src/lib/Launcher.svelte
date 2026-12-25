<script lang="ts">
  import { backend, type AppState, type ModuleId } from '../api'
  import ChooseWindows from './ChooseWindows.svelte'
  import Frame from './Frame.svelte'
  import Settings from './Settings.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  let settings = $state(false)
  const modules: { id: ModuleId; name: string }[] = [
    { id: 'windows', name: 'Fenêtres & souris' },
    { id: 'craft', name: 'Prix & craft' },
    { id: 'jobs', name: 'Métiers' },
    { id: 'ganymede', name: 'Ganymède' },
    { id: 'travel', name: 'Déplacements' },
    { id: 'loot', name: 'Butin' },
    { id: 'almanax', name: 'Almanax' },
    { id: 'archi', name: 'Archimonstres' },
    { id: 'notes', name: 'Pense-bête' },
    { id: 'timers', name: 'Minuteurs' },
    { id: 'session', name: 'Session' },
  ]
</script>

<Frame title={settings && !app.choosing ? 'Réglages' : 'ModuloFus'} state={app} pinned={app.settings.launcher.pinned}>
  {#snippet actions()}
    <button aria-label="Réglages" title="Réglages" aria-pressed={settings} onclick={() => (settings = !settings)}>
      <svg viewBox="0 0 24 24"><path d="M4 7h10M18 7h2M4 17h2M10 17h10" /><circle cx="16" cy="7" r="2" /><circle cx="8" cy="17" r="2" /></svg>
    </button>
  {/snippet}
  {#if app.warning}
    <div role="alert" class="row"><p class="warn grow">{app.warning}</p>
      <button class="btn" onclick={() => backend.invoke('dismiss_warning')}>Fermer</button></div>
  {/if}
  {#if app.needsAdmin}
    <p class="warn">Dofus est lancé en administrateur. Quitte ModuloFus (icône près de l'horloge), puis relance-le en administrateur.</p>
  {/if}
  {#if app.choosing}
    <ChooseWindows state={app} />
  {:else if settings}
    <Settings state={app} />
  {:else}
    {#each modules as { id, name } (id)}
      <div class="row">
        {let on = $derived(app.settings.panels[id].enabled)}
        <button class="grow link" disabled={!on} onclick={() => backend.invoke('show_panel', { id })}>{name}</button>
        <Switch label={name} {on} change={(on) => backend.invoke('set_enabled', { id, on })} />
      </div>
    {/each}
  {/if}
</Frame>
