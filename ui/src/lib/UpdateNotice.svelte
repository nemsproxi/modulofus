<script lang="ts">
  import { backend, type AppState } from '../api'

  /** `full` : dans les réglages, montre aussi les états sans importance. */
  let { state: app, full = false }: { state: AppState; full?: boolean } = $props()
  let u = $derived(app.update)
</script>

{#if u.status === 'installing'}
  <p class="box">Installation de la version {u.version}. ModuloFus va redémarrer.</p>
{:else if u.status === 'downloading'}
  <p class="mut">Téléchargement de la version {u.version}…</p>
{:else if u.status === 'ready' || u.status === 'available'}
  <div class="box">
    <b>Version {u.version} {u.status === 'ready' ? 'prête' : 'disponible'}</b>
    {#if u.status === 'ready' && u.failedBefore}<p class="warn">La dernière installation n'a pas abouti.</p>
    {:else if u.status === 'ready' && app.settings.auto_update}<p class="mut">Elle s'installera quand tu quitteras ModuloFus.</p>{/if}
    <button class="btn" onclick={() => backend.invoke('update_install')}>Installer et redémarrer</button>
  </div>
{:else if u.status === 'failed'}
  {#if full}<p class="warn">{u.reason}</p>{/if}
{:else if u.status === 'checking'}
  {#if full}<p class="mut">Vérification…</p>{/if}
{/if}

<style>
  .box { margin: 6px 0; padding: 8px 10px; background: var(--bar); border: 1px solid var(--ac); border-radius: 4px; }
  .box p { margin: 2px 0 6px; }
  .box .btn { margin-top: 4px; }
</style>
