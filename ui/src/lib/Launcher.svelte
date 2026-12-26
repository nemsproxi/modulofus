<script lang="ts">
  import { untrack } from 'svelte'
  import { backend, sameAction, triggerName, type AppState } from '../api'
  import ChooseWindows from './ChooseWindows.svelte'
  import { plural } from './format'
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import { LOST, relay } from './listening'
  import { changes } from './live.svelte'
  import { groups, type Pane } from './modules'
  import Settings from './Settings.svelte'
  import { BAR, DRAWER, shell } from './shell.svelte'
  import TodoList from './TodoList.svelte'
  import UpdateNotice from './UpdateNotice.svelte'
  import type { NetStatus } from '../workshop'

  let { state: app }: { state: AppState } = $props()
  type Drawer = 'modules' | 'todo' | 'settings' | 'notice'
  let wanted = $state<Drawer | null>(null)
  let installing = $derived(app.update.status === 'installing')
  /** Le choix des fenêtres attend une réponse : le moteur ne suit aucun personnage avant. */
  let asking = $derived(app.choosing || installing)
  const heard = changes()
  let lost = $state(false)
  /** Objets suivis vus à bon prix, pas encore montrés dans À acheter. */
  let spotted = $state(0)
  $effect(() => {
    void heard.count
    void backend.invoke<NetStatus>('net_status').then((s) => (lost = !!s?.lost))
    void backend.invoke<number>('watch_count').then((n) => (spotted = n ?? 0))
  })
  let messages = $derived([app.needsAdmin && 'admin', app.warning && `avis ${app.warning}`, app.whatsNew && 'nouveautés', lost && 'écoute', ...app.alarms.map((a) => `alarme ${a}`)].filter((m) => typeof m === 'string'))
  /** Messages refermés par le joueur : ils ne se rouvrent pas tout seuls, sauf s'ils ont disparu entre-temps. */
  let closed = $state<string[]>([])
  $effect(() => {
    const now = messages // lu même quand rien n'est refermé, pour suivre la suite
    untrack(() => {
      const still = closed.filter((m) => now.includes(m))
      if (still.length !== closed.length) closed = still
    })
  })
  let drawer = $derived<Drawer | null>(asking ? 'notice' : (wanted ?? (messages.some((m) => !closed.includes(m)) ? 'notice' : null)))
  let stop = $derived(app.settings.bindings.find(([, a]) => sameAction(a, 'stopRepeat'))?.[0])
  let update = $derived(app.update.status === 'ready' || app.update.status === 'available' ? app.update.version : null)
  const titles = { modules: 'Mes modules', todo: 'Que faire maintenant', settings: 'Réglages', notice: 'ModuloFus' }

  $effect(() => { shell.width = drawer ? BAR + DRAWER : null })
  function go(to: Drawer | null) {
    if (app.choosing) void backend.invoke('skip_choice')
    closed = messages
    wanted = to
  }
  const close = () => go(null)
  const toggle = (d: Drawer) => go(drawer === d ? null : d)
  const on = (p: Pane) => app.settings.panels[p.id].enabled
  const live = (p: Pane) => app.settings.panels[p.id].visible
  const news = (p: Pane) => (p.id === 'ideas' ? spotted : 0)
  const nameOf = (p: Pane) => (news(p) ? `${p.name}, ${plural(spotted, 'objet suivi', 'objets suivis')} à bon prix` : p.name)
  const show = (p: Pane) => news(p) ? backend.invoke('open_on', { id: 'deals', target: '' }) : backend.invoke(live(p) ? 'hide_panel' : 'show_panel', { id: p.id })
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && drawer) close() }} />
<div class="shell">
  <nav class="rail" aria-label="Modules">
    <div class="grip" data-tauri-drag-region title="Déplacer la barre"></div>
    <button class="r" aria-label="Mes modules" title="Mes modules" aria-expanded={drawer === 'modules'} onclick={() => toggle('modules')}><Icon name="grid" /></button>
    <button class="r" aria-label="Que faire maintenant" title="Que faire maintenant" aria-expanded={drawer === 'todo'} onclick={() => toggle('todo')}><Icon name="todo" /></button>
    {#if app.repeat}
      <button class="r repeat" title="Couper le même clic" onclick={() => backend.invoke('set_repeat', { on: false })}><Icon name="mouse" />
        <span class="sr" role="status">Même clic partout actif{stop ? `, ${triggerName(stop)} pour couper` : ''}</span></button>
    {/if}
    {#each groups as g (g.id)}
      {#if g.panes.some(on)}<div class="bunch" data-group={g.id}>
          {#each g.panes.filter(on) as p (p.id)}
            <button class={['r', { live: live(p) }]} aria-label={nameOf(p)} title={nameOf(p)} aria-pressed={live(p)} onclick={() => show(p)}><Icon name={p.id as IconName} />{#if news(p)}<b class="count" aria-hidden="true">{Math.min(spotted, 9)}</b>{/if}</button>
          {/each}
        </div>{/if}
    {/each}
    <div class="bunch">
      {#if update}<button class="r update" aria-label={`Version ${update} : mise à jour`} title={`Version ${update} : mise à jour`} aria-expanded={drawer === 'notice'} onclick={() => toggle('notice')}><Icon name="update" /></button>{/if}
      <button class="r" aria-label="Réglages" title="Réglages" aria-expanded={drawer === 'settings'} onclick={() => toggle('settings')}><Icon name="sliders" /></button>
    </div>
  </nav>

  {#if drawer}
    <section class="drawer" aria-label={titles[drawer]}>
      <header data-tauri-drag-region>
        <h2 data-tauri-drag-region>{titles[drawer]}</h2>
        <button class="tool pin" aria-label="Garder par-dessus Dofus" title="Garder par-dessus Dofus" aria-pressed={app.settings.launcher.pinned} onclick={() => backend.invoke('set_pinned', { on: !app.settings.launcher.pinned })}><Icon name="pin" /></button>
        <button class="tool" aria-label="Masquer ModuloFus" title="Masquer ModuloFus (il reste près de l'horloge)" onclick={() => backend.invoke('hide_window')}><Icon name="close" /></button>
        <button class="tool" aria-label="Refermer" title="Refermer" onclick={close}><Icon name="fold" /></button>
      </header>
      <div class="page">
        {#if app.alarms.length}
          <p class="alarm" role="alert"><span>Terminé : {app.alarms.join(', ')}</span><button onclick={() => backend.invoke('dismiss_alarms')}>Vu</button></p>
        {/if}
        {#if app.warning}
          <div role="alert" class="row"><p class="warn grow">{app.warning}</p>
            <button class="btn" onclick={() => backend.invoke('dismiss_warning')}>Fermer</button></div>
        {/if}
        {#if app.needsAdmin}
          <p class="warn">Dofus est en administrateur : relance ModuloFus en administrateur aussi.</p>
        {/if}
        {#if app.newerGame}<p class="warn">Dofus est passé en {app.newerGame} : des nouveautés peuvent manquer ici.</p>{/if}
        {#if lost && drawer !== 'settings'}<p class="warn">{LOST} {relay(app)}</p>{/if}
        {#if drawer !== 'settings'}<UpdateNotice state={app} />{/if}
        {#if app.whatsNew}
          <div class="news"><b>Nouveautés de la version {app.version}</b>
            <ul>{#each app.whatsNew.split('\n').filter((l) => l.trim()) as line, i (i)}<li>{line.replace(/^\s*-\s*/, '')}</li>{/each}</ul>
            <button class="btn" onclick={() => backend.invoke('dismiss_news')}>Compris</button></div>
        {/if}
        {#if installing}<!-- Rien à choisir : l'appli redémarre. -->
        {:else if app.choosing && drawer === 'notice'}<ChooseWindows state={app} />
        {:else if drawer === 'settings'}<Settings state={app} />
        {:else if drawer === 'todo'}<TodoList state={app} />
        {:else if drawer === 'modules'}
          {#each groups as g (g.id)}
            <div data-group={g.id}>
              <h3>{g.title}</h3>
              <div class="cells">
                {#each g.panes as p (p.id)}
                  <button class="cell" role="switch" aria-checked={on(p)} aria-label={p.name} title={p.tabs?.map((t) => t.name).join(', ')} onclick={() => backend.invoke('set_enabled', { id: p.id, on: !on(p) })}>
                    <Icon name={p.id as IconName} /><span>{p.name}</span></button>
                {/each}
              </div>
            </div>
          {/each}
          <p class="mut version">Version {app.version}{app.update.status === 'upToDate' ? ', à jour' : ''}</p>
        {/if}
      </div>
    </section>
  {/if}
</div>

<style>
  .shell { display: flex; align-items: stretch; }
  .rail { flex: none; width: 48px; padding-bottom: 4px; background: var(--bg); border: 1px solid var(--frame); }
  .grip { height: 18px; background: radial-gradient(circle, var(--mut) 1.1px, transparent 1.4px) center / 6px 6px; background-clip: content-box; padding: 4px 11px 2px; opacity: .6; cursor: move; }
  .grip:hover { opacity: 1; }
  .bunch { margin-top: 4px; padding-top: 4px; border-top: 1px solid var(--edge); }
  .r { width: 46px; height: 34px; display: grid; place-items: center; color: var(--h); transition: background .12s, color .12s; }
  .r :global(.ic) { width: 20px; height: 20px; }
  .r { position: relative; }
  .count { position: absolute; top: 2px; right: 4px; min-width: 15px; height: 15px; padding: 0 3px; border-radius: 8px; background: var(--ink); color: var(--bg); font-size: 11px; font-weight: 700; line-height: 15px; text-align: center; }
  .r + .r { margin-top: 1px; }
  .r:hover { background: var(--hover); }
  .r:active :global(.ic), .cell:active { transform: scale(.94); }
  .r:focus-visible { outline-offset: -2px; }
  .r.live { background: var(--h); color: var(--hink); }
  .r.live:focus-visible { outline-color: var(--hink); }
  .r[aria-expanded='true'] { background: var(--ink); color: var(--bg); }
  .r[aria-expanded='true']:focus-visible { outline-color: var(--bg); }
  .r.repeat { background: #ff563c; color: #1d0500; }
  .r.update { background: #c1e02b; color: #1a2008; }
  .r.update :global(.ic) { animation: nudge 2.4s ease-in-out infinite; }
  .drawer { flex: 1; background: var(--bg); border: 1px solid var(--frame); border-left: 0; animation: open .18s ease-out; }
  header { display: flex; align-items: center; height: 40px; padding: 0 4px 0 14px; }
  h2 { flex: 1; margin: 0; font-size: 18px; font-weight: 600; }
  .tool { width: 32px; height: 32px; display: grid; place-items: center; color: var(--mut); }
  .tool:hover { color: var(--ink); background: var(--hover); }
  .tool :global(.ic) { width: 17px; height: 17px; }
  .pin[aria-pressed='true'] { color: var(--ink); }
  .pin[aria-pressed='true'] :global(.ic) { fill: currentColor; }
  .page { padding: 2px 14px 14px; max-height: 700px; overflow-y: auto; }
  h3 { color: var(--h); font-size: 14px; }
  .cells { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; }
  .cells .cell { display: flex; align-items: center; gap: 8px; width: auto; min-height: 44px; height: auto; padding: 4px 6px 4px 10px; border-radius: 0; background: var(--field); color: var(--mut); transition: background .12s, color .12s, box-shadow .12s, transform .12s; }
  .cells .cell::after { content: none; }
  .cells .cell[aria-checked='true'] { background: var(--field); color: var(--ink); box-shadow: inset 3px 0 0 var(--h); }
  .cells .cell:hover { background: var(--lift); }
  .cell[aria-checked='true'] :global(.ic) { color: var(--h); }
  .cell span { line-height: 1.2; }
  .version { margin: 12px 0 0; }
  .news { margin: 6px 0; padding: 8px 10px; background: var(--field); }
  .news ul { margin: 4px 0 8px; padding-left: 18px; }
  .alarm { display: flex; justify-content: space-between; gap: 8px; margin: 0 0 6px; padding: 7px 12px; background: var(--ink); color: var(--bg); font-weight: 700; }
  .alarm button { text-decoration: underline; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  @keyframes open { from { opacity: 0; transform: translateX(-14px); } }
  @keyframes nudge { 0%, 70%, 100% { transform: none; } 85% { transform: translateY(3px); } }
</style>
