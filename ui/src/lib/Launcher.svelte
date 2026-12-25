<script lang="ts">
  import { backend, type AppState, type ModuleId } from '../api'
  import ChooseWindows from './ChooseWindows.svelte'
  import Frame from './Frame.svelte'
  import Settings from './Settings.svelte'
  import UpdateNotice from './UpdateNotice.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  let settings = $state(false)
  const groups: { title: string; modules: { id: ModuleId; name: string }[] }[] = [
    { title: 'Jeu', modules: [
      { id: 'windows', name: 'Fenêtres & souris' },
      { id: 'screen', name: 'Lecture automatique' },
      { id: 'network', name: 'Écoute réseau' },
      { id: 'search', name: 'Recherche globale' },
    ] },
    { title: 'Kamas', modules: [
      { id: 'craft', name: 'Prix & craft' },
      { id: 'ideas', name: 'Idées de craft' },
      { id: 'deals', name: 'Bonnes affaires' },
      { id: 'share', name: 'Prix partagés' },
      { id: 'jobs', name: 'Métiers' },
      { id: 'trades', name: 'Achats & ventes' },
      { id: 'sell', name: 'Prix de vente' },
      { id: 'crush', name: 'Brisage' },
      { id: 'session', name: 'Session' },
    ] },
    { title: 'Monde', modules: [
      { id: 'travel', name: 'Déplacements' },
      { id: 'hunt', name: 'Chasse au trésor' },
      { id: 'harvest', name: 'Récolte' },
      { id: 'quests', name: 'Quêtes' },
      { id: 'dungeons', name: 'Donjons' },
      { id: 'turn', name: 'Tour de jeu' },
      { id: 'loot', name: 'Butin' },
      { id: 'almanax', name: 'Almanax' },
      { id: 'archi', name: 'Archimonstres' },
      { id: 'ganymede', name: 'Ganymède' },
    ] },
    { title: 'Aide-mémoire', modules: [
      { id: 'notes', name: 'Pense-bête' },
      { id: 'timers', name: 'Minuteurs' },
    ] },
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
  {#if app.newerGame}<p class="warn">Dofus est passé en {app.newerGame}. Des objets, recettes ou lieux récents peuvent manquer ici jusqu'à la prochaine version de ModuloFus.</p>{/if}
  {#if !settings || app.choosing}<UpdateNotice state={app} />{/if}
  {#if app.whatsNew}
    <div class="news"><b>Nouveautés de la version {app.version}</b>
      <ul>{#each app.whatsNew.split('\n').filter((l) => l.trim()) as line, i (i)}<li>{line.replace(/^\s*-\s*/, '')}</li>{/each}</ul>
      <button class="btn" onclick={() => backend.invoke('dismiss_news')}>Compris</button></div>
  {/if}
  {#if app.update.status === 'installing'}<!-- Rien à choisir : l'appli redémarre. -->
  {:else if app.choosing}
    <ChooseWindows state={app} />
  {:else if settings}
    <Settings state={app} />
  {:else}
    {#each groups as g (g.title)}
      <h3>{g.title}</h3>
      {#each g.modules as { id, name } (id)}
        <div class="row">
          {let on = $derived(app.settings.panels[id].enabled)}
          <button class="grow link" disabled={!on} onclick={() => backend.invoke('show_panel', { id })}>{name}</button>
          <Switch label={name} {on} change={(on) => backend.invoke('set_enabled', { id, on })} />
        </div>
      {/each}
    {/each}
    <p class="mut version">Version {app.version}{app.update.status === 'upToDate' ? ', à jour' : ''}</p>
  {/if}
</Frame>

<style>
  h3 { margin: 8px 0 0; }
  h3:first-child { margin-top: 0; }
  .row { min-height: 28px; }
  .version { margin: 8px 0 0; }
  .news { margin: 6px 0; padding: 8px 10px; background: var(--bar); border-radius: 4px; }
  .news ul { margin: 4px 0 8px; padding-left: 18px; }
</style>
