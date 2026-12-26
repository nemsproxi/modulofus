<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { NetStatus } from '../workshop'
  import { ago, kamas, plural } from './format'
  import { LOST, relay } from './listening'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import { openSite } from './links'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let status = $state.raw<NetStatus | null>(null)
  $effect(() => {
    void live.count
    void backend.invoke<NetStatus>('net_status').then((s) => (status = s))
  })
  let busy = $state(false)
  let error = $state('')
  async function install() {
    ;[busy, error] = [true, '']
    try { await backend.invoke('net_install') } catch (e) { error = String(e) }
    busy = false
  }
  const words = { offers: 'Prix de l’HDV', bought: 'Acheté', listed: 'Mis en vente', sold: 'Vendu', crushed: 'Brisé' }
</script>

<Frame title="Écoute réseau" state={app} pinned={app.settings.panels.network.pinned}
  help="ModuloFus écoute sans rien envoyer : rien ne quitte ton PC. Ankama peut y voir une infraction, à toi de décider. En jeu et rien n'arrive ? Change de carte ou ouvre l'HDV.">
  {#if status?.phase === 'missing'}
    <p class="empty"><b>Il manque Npcap, un pilote gratuit</b></p>
    <button class="btn main" disabled={busy} onclick={install}><Icon name="update" />{busy ? 'Téléchargement…' : 'Installer Npcap'}</button>
    <p class="mut">Du site officiel. Garde les options proposées.</p>
    {#if error}<p class="warn" role="alert">{error}</p><div class="buttons"><button class="btn" onclick={() => openSite('https://npcap.com/#download')}>Ouvrir la page de Npcap</button></div>{/if}
  {:else if status?.phase === 'failed'}
    <p class="warn" role="alert">{status.error}</p>
  {:else if status?.phase === 'listening' && status.lost}
    <p class="warn" role="alert">{LOST}</p>
    <p class="mut">{relay(app)}</p>
  {:else if status?.phase === 'listening' && !status.traffic}
    <p class="empty"><b>En attente de Dofus</b></p>
  {:else if status?.phase === 'listening'}
    <p class="on"><Icon name="check" />Dofus est écouté</p>
    <div class="tiles">
      <div><span>Stock</span><b>{status.stock ? plural(status.stock, 'objet') : "ouvre l'HDV"}</b></div>
      {#if status.averages}<div><span>Prix moyens</span><b>{plural(status.averages, 'objet')}</b></div>{/if}
    </div>
    {#each Object.entries(status.kamas) as [name, n] (name)}
      <div class="line"><span class="grow">{name}</span><span class="num">{kamas(n)}</span></div>
    {/each}
    {#if status.recent.length}
      <details><summary>Dernières infos</summary>
        {#each status.recent as r, i (i)}
          <div class="line"><span class="grow">{words[r.what]} : {r.what === 'offers' || r.what === 'crushed' ? '' : `${kamas(r.quantity)} × `}{r.name}<br /><span class="mut">{ago(r.at)}{r.what === 'crushed' ? `, ${plural(r.quantity, 'rune')}` : ''}</span></span>
            <span class="num">{kamas(r.price)}{r.what === 'crushed' ? ' %' : ''}</span></div>
        {/each}
      </details>
    {/if}
  {:else}<p class="empty"><b>{app.settings.panels.network.enabled ? 'Démarrage en cours' : "L'écoute est coupée"}</b></p>
  {/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .on { display: flex; align-items: center; gap: 6px; font-weight: 600; }
  .on :global(.ic) { width: 16px; height: 16px; stroke-width: 2.6; }
  .line { display: flex; align-items: center; gap: 10px; min-height: 28px; line-height: 1.3; }
  details .line { min-height: 42px; }
</style>
