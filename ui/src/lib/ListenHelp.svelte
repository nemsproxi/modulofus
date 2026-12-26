<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { NetStatus } from '../workshop'
  import Icon from './Icon.svelte'
  import { changes } from './live.svelte'
  import ModuleView from './ModuleView.svelte'

  /** Sous une liste vide qui se remplirait avec l'écoute réseau : de quoi l'activer sans chercher dans les réglages. */
  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let on = $derived(app.settings.panels.network.enabled)
  /** Activée, il lui manque encore Npcap. */
  let missing = $state(false)
  let error = $state('')
  $effect(() => {
    void live.count
    if (!on) { missing = false; return }
    void backend.invoke<NetStatus>('net_status').then((s) => (missing = s?.phase === 'missing'))
  })
  async function start() {
    error = ''
    try { await backend.invoke('set_enabled', { id: 'network', on: true }) } catch (e) { error = String(e) }
    live.bump()
  }
</script>

{#if !on}
  <div class="help">
    <button type="button" class="btn" onclick={start}><Icon name="network" />Activer l'écoute réseau</button>
    <p class="mut">Elle écoute Dofus sans rien envoyer. Ankama peut y voir une infraction : à toi de décider.</p>
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
  </div>
{:else if missing}<ModuleView id="network" state={app} embedded />{/if}

<style>
  .help { margin: 8px 0; }
  .btn { display: flex; align-items: center; justify-content: center; gap: 8px; width: 100%; }
  p { margin: 5px 0 0; }
</style>
