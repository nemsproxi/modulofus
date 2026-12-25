<script lang="ts">
  import { open as pick } from '@tauri-apps/plugin-dialog'
  import { backend, inTauri, type AppState } from '../api'
  import Frame from './Frame.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  let error = $state('')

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
  <div class="row"><span class="grow">{app.companionOpen ? 'Ouvert' : 'Fermé'}</span>
    {#if app.companionOpen}
      <button class="btn" onclick={() => run('companion_beside')}>Coller à ModuloFus</button>
    {:else}
      <button class="btn" onclick={() => run('companion_open')}>Ouvrir Ganymède</button>
    {/if}</div>
  {#if error}
    <p class="warn" role="alert">{error}</p>
    <button class="btn" onclick={choose}>Choisir le programme</button>
  {/if}
  <div class="row"><span class="grow">Ganymède par-dessus Dofus</span>
    <Switch label="Ganymède par-dessus Dofus" on={app.settings.companion.pinned} change={(on) => run('companion_pin', { on })} /></div>
  <p class="mut">Collée à la fenêtre principale, l'appli Ganymède se déplace avec elle.</p>
</Frame>
