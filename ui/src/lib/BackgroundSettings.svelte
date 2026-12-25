<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { NetStatus } from '../workshop'
  import { changes } from './live.svelte'
  import { background } from './modules'
  import ModuleView from './ModuleView.svelte'
  import Switch from './Switch.svelte'

  type Id = (typeof background)[number]['id']
  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let sharing = $state(false)
  /** Ce qui empêche l'écoute réseau de servir. */
  let trouble = $state('')
  let open = $state<Id | null>(null)
  let error = $state('')
  $effect(() => {
    void live.count
    void backend.invoke<{ on: boolean }>('share_status').then((s) => (sharing = !!s?.on))
    void backend.invoke<NetStatus>('net_status').then((s) => (trouble = s?.phase === 'missing' ? 'Npcap reste à installer' : s?.lost ? 'Ne comprend plus Dofus depuis sa mise à jour' : ''))
  })
  const on = (id: Id) => app.settings.panels[id].enabled && (id !== 'share' || sharing)
  async function set(id: Id, value: boolean) {
    error = ''
    try {
      await backend.invoke('set_enabled', { id, on: value })
      if (id === 'share') { await backend.invoke('share_set', { on: value }); sharing = value }
      // Le partage demande de choisir ses serveurs, et l'écoute réseau parfois d'installer Npcap.
      if (value && id !== 'screen') open = id
    } catch (e) { error = String(e) }
    live.bump()
  }
</script>

{#each background as b (b.id)}
  {let problem = $derived(b.id === 'network' && on('network') ? trouble : '')}
  <div class="row"><span class="grow text">{b.name}<br /><span class={problem ? 'warn' : 'mut'}>{problem || b.help}</span></span>
    <button class="small-link" aria-expanded={open === b.id} aria-label={`Détails : ${b.name}`} onclick={() => (open = open === b.id ? null : b.id)}>{open === b.id ? 'Fermer' : 'Détails'}</button>
    <Switch label={b.name} on={on(b.id)} change={(value) => set(b.id, value)} /></div>
  {#if open === b.id}<div class="details"><ModuleView id={b.id} state={app} embedded /></div>{/if}
{/each}
{#if error}<p class="warn" role="alert">{error}</p>{/if}

<style>
  .text { padding: 5px 0; }
  .details { padding: 4px 0 4px 12px; border-left: 3px solid var(--edge); animation: down .16s ease-out; }
  @keyframes down { from { opacity: 0; transform: translateY(-6px); } }
</style>
