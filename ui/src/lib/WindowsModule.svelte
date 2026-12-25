<script lang="ts">
  import { backend, type Account, type AppState } from '../api'
  import Frame from './Frame.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  const layouts = [{ id: 'row', name: 'Côte à côte' }, { id: 'grid', name: 'Mosaïque' }, { id: 'main', name: 'Une grande' }]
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
          <button class="grow link" onclick={() => backend.invoke('activate', { id: a.id })}>{a.name ?? 'Non connecté'}</button>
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
      <p class="mut">Aucune fenêtre choisie</p>
    {/each}
  </div>
  <div class="row top">
    <span class={['grow', app.newWindows ? 'warn' : 'mut']}>{app.newWindows ? `${app.newWindows} nouvelle${app.newWindows > 1 ? 's' : ''} fenêtre${app.newWindows > 1 ? 's' : ''} Dofus` : ''}</span>
    <button class="btn" onclick={() => backend.invoke('start_choice')}>Choisir mes fenêtres</button>
  </div>
  {#if app.accounts.length > 1}
    <div class="buttons" role="group" aria-label="Ranger les fenêtres">
      {#each layouts as { id, name } (id)}<button class="btn" onclick={() => backend.invoke('arrange', { layout: id })}>{name}</button>{/each}
      {#if app.canUndoArrange}<button class="btn" onclick={() => backend.invoke('undo_arrange')}>Remettre comme avant</button>{/if}
    </div>
  {/if}
  <div class="row">
    <span class="grow">Même clic partout</span>
    <Switch label="Même clic partout" on={app.repeat} change={(on) => backend.invoke('set_repeat', { on })} />
  </div>
</Frame>

<style>
  .active .link { color: var(--ac); font-weight: 700; }
  .faded { opacity: .4; }
  .grip { width: 14px; height: 24px; display: grid; place-items: center; cursor: grab; color: var(--mut); }
  .grip svg { width: 10px; height: 16px; stroke: currentColor; stroke-width: 2.4; stroke-linecap: round; }
  .top { border-top: 1px solid var(--edge); }
</style>
