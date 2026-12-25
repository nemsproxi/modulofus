<script lang="ts">
  import { backend, type Account, type AppState } from '../api'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  const layouts = [{ id: 'row', name: 'Côte à côte', icon: 'row' }, { id: 'grid', name: 'Mosaïque', icon: 'mosaic' }, { id: 'main', name: 'Une grande', icon: 'main' }] as const
  let dragged = $state<string | null>(null)
  let names = $derived(app.accounts.flatMap((a) => a.name ?? []))

  /** Place un personnage à un autre rang, puis enregistre. */
  function move(name: string, to: number) {
    if (to < 0 || to >= names.length) return
    const next = names.filter((n) => n !== name)
    next.splice(to, 0, name)
    void backend.invoke('set_order', { names: next })
  }
  function keys(e: KeyboardEvent, name: string) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[e.key]
    if (!step) return
    e.preventDefault()
    move(name, names.indexOf(name) + step)
  }
  function drop(e: DragEvent, a: Account) {
    e.preventDefault()
    if (dragged && a.name && dragged !== a.name) move(dragged, names.indexOf(a.name))
    dragged = null
  }
</script>

<Frame title="Fenêtres & souris" state={app} pinned={app.settings.panels.windows.pinned}>
  <div role="list">
    {#each app.accounts as a (a.id)}
      <div role="listitem" ondragover={(e) => dragged && e.preventDefault()} ondrop={(e) => drop(e, a)}>
        <div class={['row', { active: a.active, faded: dragged !== null && dragged === a.name }]}>
          {#if a.name}
            <button class="grip" aria-label={`Déplacer ${a.name}`} title="Glisser, ou flèches haut et bas" draggable="true"
              ondragstart={() => (dragged = a.name)} ondragend={() => (dragged = null)} onkeydown={(e) => keys(e, a.name!)}>
              <svg viewBox="0 0 10 16"><path d="M2 3h.01M8 3h.01M2 8h.01M8 8h.01M2 13h.01M8 13h.01" /></svg>
            </button>
          {/if}
          <button class="grow who" onclick={() => backend.invoke('activate', { id: a.id })}>{a.name ?? 'Non connecté'}</button>
          {#if a.alert}<span class="tag" title={`Appelle, n° ${a.alert} dans la file`}>{a.alert}</span>{/if}
          {#if a.minimized}<span class="mut">réduite</span>{/if}
          {#if a.name}
            <input type="checkbox" aria-label={`Répéter sur ${a.name}`} title={`Répéter sur ${a.name}`} checked={a.checked}
              onchange={(e) => backend.invoke('set_checked', { name: a.name, on: e.currentTarget.checked })} />
          {/if}
        </div>
        {#if app.repeat && !a.sameShape}<p class="warn">Taille différente, le clic peut tomber à côté</p>{/if}
      </div>
    {:else}
      <p class="empty"><b>Aucune fenêtre choisie</b>Lance Dofus, puis choisis les fenêtres de tes personnages.</p>
    {/each}
  </div>
  <div class="row">
    <span class="grow">Même clic partout<br /><span class="mut">Sur les personnages cochés</span></span>
    <Switch label="Même clic partout" on={app.repeat} change={(on) => backend.invoke('set_repeat', { on })} />
  </div>
  {#if app.accounts.length > 1}
    <h3>Ranger les fenêtres</h3>
    <div class="even" role="group" aria-label="Ranger les fenêtres">
      {#each layouts as { id, name, icon } (id)}<button class="btn" onclick={() => backend.invoke('arrange', { layout: id })}><Icon name={icon} />{name}</button>{/each}
    </div>
    {#if app.canUndoArrange}<button class="btn undo" onclick={() => backend.invoke('undo_arrange')}>Remettre comme avant</button>{/if}
  {/if}
  {#if app.newWindows}<p class="warn">{app.newWindows} nouvelle{app.newWindows > 1 ? 's' : ''} fenêtre{app.newWindows > 1 ? 's' : ''} Dofus</p>{/if}
  <button class={app.newWindows || !app.accounts.length ? 'btn main' : 'more'} onclick={() => backend.invoke('start_choice')}>Choisir mes fenêtres</button>
</Frame>

<style>
  [role='listitem'] { border-bottom: 1px solid var(--line); }
  [role='listitem'] > .row { min-height: 40px; border: 0; margin: 0 -6px; padding: 0 6px; }
  [role='listitem'] > .row:hover { background: var(--lift); }
  .active { background: var(--field); box-shadow: inset 3px 0 0 var(--h); }
  .active .who { color: var(--h); font-weight: 600; }
  .who { min-height: 40px; font-size: 15px; }
  .faded { opacity: .4; }
  .grip { width: 16px; height: 28px; display: grid; place-items: center; cursor: grab; color: var(--mut); }
  .grip svg { width: 10px; height: 16px; stroke: currentColor; stroke-width: 2.4; stroke-linecap: round; }
  .even .btn { display: grid; justify-items: center; gap: 3px; padding: 8px 2px 6px; font-size: 13px; }
  .even :global(.ic) { width: 20px; height: 20px; color: var(--h); }
  .undo { width: 100%; text-align: center; }
</style>
