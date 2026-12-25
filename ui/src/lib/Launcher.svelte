<script lang="ts">
  import { backend, type AppState, type ModuleId } from '../api'
  import Frame from './Frame.svelte'
  import Settings from './Settings.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  let settings = $state(false)
  const modules: { id: ModuleId; name: string; ready: boolean }[] = [
    { id: 'windows', name: 'Fenêtres & souris', ready: true },
    { id: 'craft', name: 'Prix & craft', ready: true },
    { id: 'jobs', name: 'Métiers', ready: true },
    { id: 'ganymede', name: 'Ganymède', ready: false },
  ]
</script>

<Frame title={settings ? 'Réglages' : 'ModuloFus'} state={app} pinned={app.settings.launcher.pinned}>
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
  {#if settings}
    <Settings state={app} />
  {:else}
    {#each modules as { id, name, ready } (id)}
      <div class="row">
        {#if ready}
          {let on = $derived(app.settings.panels[id].enabled)}
          <button class="grow link" disabled={!on} onclick={() => backend.invoke('show_panel', { id })}>{name}</button>
          <Switch label={name} {on} change={(on) => backend.invoke('set_enabled', { id, on })} />
        {:else}
          <span class="grow mut">{name}</span><span class="mut">Bientôt</span>
        {/if}
      </div>
    {/each}
  {/if}
</Frame>
