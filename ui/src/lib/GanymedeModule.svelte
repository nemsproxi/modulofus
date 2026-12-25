<script lang="ts">
  import { open as pick } from '@tauri-apps/plugin-dialog'
  import { backend, inTauri, type AppState } from '../api'
  import { toast } from './CopyName.svelte'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import { autoCopy, copySpot, readStep, type Step } from './ganymede'
  import { changes } from './live.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  let error = $state('')

  const live = changes()
  let step = $state.raw<Step | null>(null)
  let auto = $state(autoCopy.on)
  const setAuto = (on: boolean) => (auto = autoCopy.on = on)
  $effect(() => {
    void live.count
    void readStep().then((s) => (step = s))
  })
  async function put(s: Step['spots'][number]) {
    error = ''
    try { await copySpot(s) } catch (e) { error = String(e) }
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
    <div class="head"><h2>{step.guide}</h2></div>
    <p class="mut">Étape {step.step} sur {step.steps}, {step.profile}</p>
    {#key step.step}<div class="list spots">
      {#each step.spots as s, i (`${s.x},${s.y}`)}
        <button class={['btn', { main: i === 0, next: i > 0 }]} onclick={() => put(s)}><Icon name="copy" />{s.x},{s.y}<b>copier le trajet</b></button>
      {:else}<p class="empty">Pas de position dans cette étape.</p>{/each}
    </div>{/key}
    <div class="row"><span class="grow">Copier dès que l'étape change</span><Switch label="Copier dès que l'étape change" on={auto} change={setAuto} /></div>
  {/if}
  {#if app.companionOpen}<button class="btn next" onclick={() => run('companion_beside')}>Coller à ModuloFus</button>
    <p class="mut">Collée à la fenêtre principale, l'appli Ganymède se déplace avec elle.</p>
  {:else}<button class={['btn', step ? 'next' : 'main']} onclick={() => run('companion_open')}>Ouvrir Ganymède</button>{/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  <div class="row"><span class="grow">Ouvrir avec ModuloFus</span>
    <Switch label="Ouvrir avec ModuloFus" on={app.settings.companion.auto === true} change={(on) => run('companion_auto', { on })} /></div>
  <div class="row"><span class="grow">Ganymède par-dessus Dofus</span>
    <Switch label="Ganymède par-dessus Dofus" on={app.settings.companion.pinned} change={(on) => run('companion_pin', { on })} /></div>
  <button class="more" onclick={choose}>Choisir un autre programme</button>
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  .spots { display: grid; gap: 2px; margin: 8px 0; }
  .btn { margin: 4px 0; }
  .spots .btn { margin: 0; }
  .next { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 36px; }
  .next b { margin-left: auto; font-weight: 400; color: var(--mut); }
</style>
