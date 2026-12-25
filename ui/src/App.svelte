<script lang="ts">
  import { listen } from '@tauri-apps/api/event'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount, type Component } from 'svelte'
  import { backend, inTauri, sample, type AppState, type ModuleId } from './api'
  import ModuleView from './lib/ModuleView.svelte'
  import { placeOf } from './lib/modules'
  import { shell, widthOf } from './lib/shell.svelte'

  let { label }: { label: string } = $props()
  let app = $state.raw<AppState | null>(null)
  let page: HTMLElement
  let Special = $state.raw<Component<{ state: AppState }> | null>(null)
  // svelte-ignore state_referenced_locally
  const place = placeOf(label)
  const tabs = place?.pane.tabs
  const key = `onglet-${place?.pane.id}`
  let tab = $state<ModuleId>(start())
  let width = $derived(label === 'overlay' ? null : (shell.width ?? widthOf(label)))

  /** Dernier onglet ouvert de cette fenêtre. */
  function start(): ModuleId {
    // Dans un navigateur, l'adresse peut désigner un onglet.
    if (!inTauri) return label as ModuleId
    try { return tabs?.find((t) => t.id === localStorage.getItem(key))?.id ?? (label as ModuleId) } catch { return label as ModuleId }
  }
  function select(id: ModuleId) {
    tab = id
    try { localStorage.setItem(key, id) } catch { /* sans gravité */ }
  }
  const fit = () => void backend.invoke('fit', { height: Math.ceil(page.getBoundingClientRect().height), width })

  $effect(() => {
    document.documentElement.dataset.theme = app?.settings.theme ?? ''
    document.documentElement.dataset.group = place?.group.id ?? ''
  })
  $effect(() => { if (width !== null && app) fit() })
  onMount(() => {
    if (label === 'overlay') void import('./lib/OverlayWindow.svelte').then((m) => (Special = m.default))
    else if (!place && !['network', 'screen', 'share'].includes(label)) void import('./lib/Launcher.svelte').then((m) => (Special = m.default))
    // Aperçu dans un navigateur : de vraies vues enregistrées remplacent le moteur.
    if (!inTauri) {
      if (import.meta.env.DEV) {
        void import('./test/demo.json').then(({ default: demo }) => {
          backend.invoke = async (command) => (demo as Record<string, unknown>)[command] as never
          app = sample()
        })
      }
    }
    // Une autre fenêtre demande un onglet précis.
    const turn = () => void backend.invoke<ModuleId | null>('take_tab').then((id) => { if (id) select(id) })
    const asked = inTauri && tabs ? getCurrentWindow().listen('target', turn) : null
    void asked?.then(turn)
    const unlisten = inTauri ? listen<AppState>('state', (e) => (app = e.payload)) : null
    // Après l'abonnement, pour ne manquer aucun changement.
    void unlisten?.then(() => backend.invoke<AppState>('get_state')).then((s) => (app = s))
    const size = new ResizeObserver(fit)
    size.observe(page)
    return () => { size.disconnect(); void asked?.then((stop) => stop()); void unlisten?.then((stop) => stop()) }
  })
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} />
<div bind:this={page} style:width={width === null ? null : `${width}px`}>
  {#if app}
    {#if Special}<Special state={app} />
    {:else if place}{#key tab}<ModuleView id={tab} state={app} {select} />{/key}{/if}
  {/if}
</div>
