<script lang="ts">
  import { onMount } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { backend, sameAction, triggerName, type AppState, type ModuleId, type Trigger } from '../api'
  import type { NetStatus } from '../workshop'
  import Icon from './Icon.svelte'
  import { changes } from './live.svelte'
  import ModuleCells from './ModuleCells.svelte'
  import { groups } from './modules'
  import ModuleView from './ModuleView.svelte'
  import { FIRST } from './welcome'

  /** Premier lancement : trois écrans, chacun compris d'un coup d'œil. `done` : fini ou passé. */
  let { state: app, done }: { state: AppState; done: () => void } = $props()
  const STEPS = 3
  let step = $state(1)
  const picked = new SvelteSet<ModuleId>(FIRST)
  let error = $state('')
  let busy = $state(false)
  const live = changes()
  let net = $state.raw<NetStatus | null>(null)
  let listening = $derived(app.settings.panels.network.enabled)
  $effect(() => {
    void live.count
    if (listening) void backend.invoke<NetStatus>('net_status').then((s) => (net = s ?? null))
  })
  let shortcut = $derived(app.settings.bindings.find(([, a]) => sameAction(a, 'search'))?.[0])
  let waiting = $state(false)
  // Une seule fenêtre à regarder pour commencer.
  onMount(() => { void backend.invoke('hide_panel', { id: 'windows' }) })

  const panes = groups.flatMap((g) => g.panes)
  /** Tout ce qui est choisi va dans la barre ; seule la première fenêtre s'ouvre, à la fin. */
  async function open() {
    ;[busy, error] = [true, '']
    try {
      for (const p of panes) {
        const on = picked.has(p.id)
        if (on === app.settings.panels[p.id].enabled) continue
        await backend.invoke('set_enabled', { id: p.id, on })
        if (on) await backend.invoke('hide_panel', { id: p.id })
      }
      step = 2
    } catch (e) { error = String(e) }
    busy = false
  }
  /** Passé d'emblée : la barre a quand même de quoi servir. */
  async function skip() {
    if (step === 1) await open()
    done()
  }
  async function listen() {
    error = ''
    try { await backend.invoke('set_enabled', { id: 'network', on: true }) } catch (e) { error = String(e); return }
    live.bump()
  }
  async function change() {
    ;[waiting, error] = [true, '']
    try {
      const trigger = await backend.invoke<Trigger | null>('capture_trigger')
      if (trigger) await backend.invoke('set_binding', { action: 'search', trigger })
    } catch (e) { error = String(e) }
    waiting = false
  }
  async function finish() {
    const first = panes.find((p) => picked.has(p.id))
    done()
    if (first) await backend.invoke('show_panel', { id: first.id })
  }
</script>

<div class="top"><span class="dots" role="img" aria-label={`Étape ${step} sur ${STEPS}`}>{#each { length: STEPS } as _, i (i)}<i class={{ on: i < step }}></i>{/each}</span>
  <button class="small-link" disabled={busy} onclick={skip}>Passer</button></div>
{#key step}<section class="now-in">
  {#if step === 1}
    <h2>Choisis tes outils</h2>
    <ModuleCells on={(p) => picked.has(p.id)} change={(p, on) => (on ? picked.add(p.id) : picked.delete(p.id))} />
    <button class="btn main" disabled={busy || !picked.size} onclick={open}>Continuer</button>
  {:else if step === 2}
    <div class="sign"><Icon name="network" /></div>
    <h2>Prix et stock exacts ?</h2>
    <p>ModuloFus écoute ce que Dofus reçoit, sans rien envoyer.</p>
    <p class="risk"><Icon name="alert" />Ankama peut y voir une infraction</p>
    {#if listening}
      {#if net?.phase === 'missing'}<ModuleView id="network" state={app} embedded />
      {:else}<p class="yes"><Icon name="check" />Activé</p>{/if}
      <button class={['btn', net?.phase === 'missing' ? 'wide' : 'main']} onclick={() => (step = 3)}>Continuer</button>
    {:else}
      <div class="even two"><button class="btn" onclick={() => (step = 3)}>Non merci</button><button class="btn" onclick={listen}>Activer</button></div>
      <p class="mut">Sans elle : prix lus à l'écran, un peu moins sûrs, et stock à taper toi-même</p>
    {/if}
  {:else}
    <div class="sign"><Icon name="search" /></div>
    <h2>Tout se cherche d'un raccourci</h2>
    <button class="big" aria-label={`Raccourci de la recherche : ${shortcut ? triggerName(shortcut) : 'aucun'}. Changer`} disabled={waiting} onclick={change}>
      {#if waiting}Appuie sur une touche{:else}<kbd>{shortcut ? triggerName(shortcut) : 'Choisir'}</kbd><Icon name="edit" />{/if}</button>
    <button class="btn main" onclick={finish}><Icon name="check" />C'est parti</button>
  {/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
</section>{/key}

<style>
  .top { display: flex; align-items: center; justify-content: space-between; min-height: 24px; }
  .dots { display: flex; gap: 5px; }
  .dots i { width: 22px; height: 4px; background: var(--off); transition: background .2s; }
  .dots .on { background: var(--ac); }
  section { animation: arrive .18s ease-out; }
  h2 { margin: 10px 0 4px; font-size: 18px; font-weight: 600; }
  .btn.main { margin: 14px 0 0; }
  .sign { display: grid; place-items: center; height: 84px; margin-top: 10px; background: var(--field); }
  .sign :global(.ic) { width: 40px; height: 40px; }
  .risk, .yes { display: flex; align-items: center; gap: 8px; }
  .risk { color: var(--warn); }
  .yes { font-weight: 600; }
  .two { gap: 6px; margin-top: 14px; }
  .mut { margin: 0; }
  .big { display: flex; align-items: center; justify-content: center; gap: 12px; width: 100%; min-height: 64px; margin: 8px 0; border: 1px solid var(--edge); border-radius: 3px; font-size: 18px; }
  .big:hover { border-color: var(--ac); }
  .big :global(.ic) { width: 17px; height: 17px; color: var(--mut); }
  kbd { font: inherit; font-weight: 600; }
</style>
