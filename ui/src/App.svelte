<script lang="ts">
  import { listen } from '@tauri-apps/api/event'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount, tick, untrack, type Component } from 'svelte'
  import { backend, inTauri, mishap, pending, sample, type AppState, type ModuleId } from './api'
  import GanymedeWatch from './lib/GanymedeWatch.svelte'
  import ModuleView from './lib/ModuleView.svelte'
  import { placeOf } from './lib/modules'
  import { FOLDED, shell, widthOf } from './lib/shell.svelte'
  import { load } from './lib/views'

  let { label }: { label: string } = $props()
  let app = $state.raw<AppState | null>(null)
  let page: HTMLElement
  let Special = $state.raw<Component<{ state: AppState }> | null>(null)
  // svelte-ignore state_referenced_locally
  const place = placeOf(label)
  const tabs = place?.pane.tabs
  const key = `onglet-${place?.pane.id}`
  let tab = $state<ModuleId>(start())
  let wanted: ModuleId | null = null
  let refusal = $state('')
  let hush: ReturnType<typeof setTimeout> | undefined
  let width = $derived(label === 'overlay' ? null : (shell.width ?? widthOf(label)))

  /** Dernier onglet ouvert de cette fenêtre. */
  function start(): ModuleId {
    // Dans un navigateur, l'adresse peut désigner un onglet.
    if (!inTauri) return label as ModuleId
    try { return tabs?.find((t) => t.id === localStorage.getItem(key))?.id ?? (label as ModuleId) } catch { return label as ModuleId }
  }
  /** Vrai le temps que les premières réponses arrivent. */
  let held = false
  /** La fenêtre prend tout de suite la hauteur de la dernière fois : elle ne saute pas quand les réponses arrivent. */
  async function hold(id: ModuleId) {
    // La fenêtre est déjà partie.
    if (!page) return
    let last = 0
    try { last = Number(localStorage.getItem(`haut-${id}`)) } catch { /* hauteur d'avant inconnue */ }
    held = true
    page.style.minHeight = `${last || page.getBoundingClientRect().height}px`
    // Le module se charge, s'affiche, puis demande ce qu'il montre.
    await load(id)
    await tick()
    const end = performance.now() + 400
    do await new Promise((r) => setTimeout(r, 16)); while (pending.count && performance.now() < end)
    // Un autre onglet a pris la suite, ou la fenêtre est partie.
    if (tab !== id || !page) return
    held = false
    page.style.minHeight = ''
    // Retient la hauteur trouvée, même si elle n'a pas bougé.
    fit()
  }
  /** Le moteur se fait attendre : dit pareil dans toutes les fenêtres. */
  let slow = $state(false)
  let patience: ReturnType<typeof setTimeout> | undefined
  pending.changed = () => {
    if (!pending.count) { clearTimeout(patience); patience = undefined; slow = false } else patience ??= setTimeout(() => (slow = true), 300)
  }
  /** Flèches entre les onglets. */
  function turnTab(e: KeyboardEvent) {
    const from = (e.target as Element | null)?.closest?.('[role=tab]')
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
    if (!from || !step) return
    e.preventDefault()
    const all = [...from.closest('[role=tablist]')!.querySelectorAll<HTMLElement>('[role=tab]')]
    const next = all[(all.indexOf(from as HTMLElement) + step + all.length) % all.length]
    next.focus()
    next.click()
  }
  async function select(id: ModuleId) {
    if (id === tab) { wanted = id; return }
    // Chargé d'abord : la fenêtre ne se vide pas entre deux onglets.
    wanted = id
    await load(id)
    // Un autre onglet a été demandé pendant le chargement.
    if (wanted !== id) return
    const typed = document.activeElement?.getAttribute('role') === 'tab'
    tab = id
    void hold(id)
    try { localStorage.setItem(key, id) } catch { /* sans gravité */ }
    await tick()
    if (typed) page.querySelector<HTMLElement>('[role=tab][aria-selected=true]')?.focus()
  }
  /** Refus du moteur qu'aucun écran n'a pris en charge : dit seulement si le joueur vient de cliquer ou de taper. */
  function refused(e: PromiseRejectionEvent) {
    // Une demande mal formée est un défaut de ModuloFus, pas une réponse pour le joueur.
    if (typeof e.reason !== 'string' || /^(invalid args|command .* not )/i.test(e.reason) || !navigator.userActivation?.isActive) return
    e.preventDefault()
    refusal = e.reason
    clearTimeout(hush)
    hush = setTimeout(() => (refusal = ''), 5000)
  }
  function fit() {
    const height = Math.ceil(page.getBoundingClientRect().height)
    // Rien d'affiché encore : la fenêtre garde sa taille.
    if (!height) return
    void backend.invoke('fit', { height, width })
    if (place && !held && width !== FOLDED) try { localStorage.setItem(`haut-${tab}`, String(height)) } catch { /* sans gravité */ }
  }

  $effect(() => {
    document.documentElement.dataset.theme = app?.settings.theme ?? ''
    document.documentElement.dataset.group = place?.group.id ?? ''
  })
  $effect(() => { shell.hidden = !!place && !!app && !app.settings.panels[place.pane.id].visible })
  $effect(() => { if (width !== null && app) fit() })
  let started = false
  $effect.pre(() => { if (app && place && !started) { started = true; void hold(untrack(() => tab)) } })
  onMount(() => {
    if (label === 'overlay') void import('./lib/OverlayWindow.svelte').then((m) => (Special = m.default))
    else if (label === 'palette') void import('./lib/Palette.svelte').then((m) => (Special = m.default))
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
    const turn = () => void backend.invoke<ModuleId | null>('take_tab').then((id) => { if (id) { shell.called = true; void select(id) } })
    const asked = inTauri && place ? getCurrentWindow().listen('target', turn) : null
    void asked?.then(turn)
    const unlisten = inTauri ? listen<AppState>('state', (e) => (app = e.payload)) : null
    // Après l'abonnement, pour ne manquer aucun changement. Un état annoncé entre-temps est plus récent que cette réponse.
    void unlisten?.then(() => backend.invoke<AppState>('get_state')).then((s) => (app ??= s))
    const unhurt = inTauri ? listen('mishap', mishap) : null
    // Dès le premier geste, une mise à jour ne redémarre plus l'appli d'elle-même.
    const acted = () => void backend.invoke('acted')
    const gestures = ['pointerdown', 'keydown'] as const
    gestures.forEach((name) => addEventListener(name, acted, { once: true, capture: true }))
    const size = new ResizeObserver(fit)
    size.observe(page)
    return () => { size.disconnect(); gestures.forEach((name) => removeEventListener(name, acted, true)); void unhurt?.then((stop) => stop()); void asked?.then((stop) => stop()); void unlisten?.then((stop) => stop()) }
  })
</script>

<svelte:window onkeydown={turnTab} oncontextmenu={(e) => e.preventDefault()} onunhandledrejection={refused} />
<div class="root" bind:this={page} style:width={width === null ? null : `${width}px`}>
  {#if app}
    {#if Special}<Special state={app} />
    {:else if place}{#key tab}<ModuleView id={tab} state={app} {select} />{/key}{/if}
    {#if place?.pane.id === 'ganymede'}<GanymedeWatch />{/if}
    {#if slow}<div class="wait" role="progressbar" aria-label="Chargement"></div>{/if}
    {#if refusal}<p class="toast" role="status">{refusal}</p>{/if}
  {/if}
</div>

<style>
  .root { display: grid; }
  .wait { position: fixed; z-index: 4; inset: 0 0 auto; height: 3px; background: linear-gradient(90deg, transparent, var(--ac), transparent) 0 / 50% 100% no-repeat; animation: wait 1s linear infinite; }
  @keyframes wait { from { background-position: -100% 0; } to { background-position: 200% 0; } }
</style>
