<script lang="ts">
  import { open as pick } from '@tauri-apps/plugin-dialog'
  import { backend, inTauri, type AppState } from '../api'
  import { say, toast } from './CopyName.svelte'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import Switch from './Switch.svelte'
  import { copyChoice, hopsOf, route, spot } from './world'

  let { state: app }: { state: AppState } = $props()
  let error = $state('')

  interface Step { profile: string; guide: string; step: number; steps: number; spots: { x: number; y: number; zaap: [number, number] | null }[] }
  const live = changes()
  let step = $state.raw<Step | null>(null)
  let auto = $state(read())
  function read() { try { return localStorage.getItem('ganymede-copy') === '1' } catch { return false } }
  function setAuto(on: boolean) { auto = on; try { localStorage.setItem('ganymede-copy', on ? '1' : '0') } catch { /* sans gravité */ } }
  $effect(() => {
    void live.count
    void backend.invoke<Step | null>('ganymede_step').then((next) => {
      next ??= null
      const moved = step && next && (step.guide !== next.guide || step.step !== next.step)
      step = next
      // Le presse-papiers n'est touché qu'au changement d'étape, jamais à l'ouverture.
      if (moved && auto && next?.spots.length) void put(next.spots[0])
    }, () => (step = null))
  })
  const command = (s: Step['spots'][number]) => {
    const { space, mode } = copyChoice()
    return route(spot(s.x, s.y), space, hopsOf(mode), s.zaap ? { x: s.zaap[0], y: s.zaap[1] } : undefined)
  }
  async function put(s: Step['spots'][number]) {
    error = ''
    try { await backend.invoke('copy_text', { text: command(s) }); say(command(s)) } catch (e) { error = String(e) }
  }

  async function run(command: string, args?: Record<string, unknown>) {
    error = ''
    try {
      await (args ? backend.invoke(command, args) : backend.invoke(command))
    } catch (e) { error = String(e) }
  }
  async function choose() {
    const path = inTauri ? await pick({ filters: [{ name: 'Programme', extensions: ['exe'] }] }) : null
    if (path) await run('companion_choose', { path })
  }
</script>

<Frame title="Ganymède" state={app} pinned={app.settings.panels.ganymede.pinned}>
  {#if step}
    <p><b>{step.guide}</b><br /><span class="mut">Étape {step.step} sur {step.steps}, {step.profile}</span></p>
    {#each step.spots as s (`${s.x},${s.y}`)}
      <button class="row link go" onclick={() => put(s)}><span class="grow">{s.x},{s.y}</span><span class="mut">copier le trajet</span></button>
    {:else}<p class="mut">Pas de position dans cette étape.</p>{/each}
    <div class="row"><span class="grow">Copier dès que l'étape change</span><Switch label="Copier dès que l'étape change" on={auto} change={setAuto} /></div>
  {/if}
  <div class="row"><span class="grow">{app.companionOpen ? 'Ouvert' : 'Fermé'}</span>
    {#if app.companionOpen}
      <button class="btn" onclick={() => run('companion_beside')}>Coller à ModuloFus</button>
    {:else}
      <button class="btn" onclick={() => run('companion_open')}>Ouvrir Ganymède</button>
    {/if}</div>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  <div class="row"><span class="grow">Ganymède par-dessus Dofus</span>
    <Switch label="Ganymède par-dessus Dofus" on={app.settings.companion.pinned} change={(on) => run('companion_pin', { on })} /></div>
  <button class="btn" onclick={choose}>Choisir un autre programme</button>
  <p class="mut">Collée à la fenêtre principale, l'appli Ganymède se déplace avec elle.</p>
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .go { width: 100%; }
</style>
