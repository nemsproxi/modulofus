<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { NetStatus } from '../workshop'
  import { ago, kamas, plural } from './format'
  import { LOST, relay } from './listening'
  import Frame from './Frame.svelte'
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

<Frame title="Écoute réseau" state={app} pinned={app.settings.panels.network.pinned}>
  {#if status?.phase === 'missing'}
    <p>Pour écouter Dofus, il faut <b>Npcap</b>, un pilote gratuit, à installer une seule fois.</p>
    <ol>
      <li>Clique sur « Installer Npcap » : ModuloFus le prend sur le site officiel et l'ouvre.</li>
      <li>Accepte la demande de Windows, puis garde les options proposées.</li>
      <li>C'est tout : l'écoute démarre toute seule.</li>
    </ol>
    <div class="buttons"><button class="btn" disabled={busy} onclick={install}>{busy ? 'Téléchargement…' : 'Installer Npcap'}</button></div>
    {#if error}<p class="warn" role="alert">{error}</p><div class="buttons"><button class="btn" onclick={() => openSite('https://npcap.com/#download')}>Ouvrir la page de Npcap</button></div>{/if}
  {:else if status?.phase === 'failed'}
    <p class="warn" role="alert">{status.error}</p>
  {:else if status?.phase === 'listening' && status.lost}
    <p class="warn" role="alert">{LOST}</p>
    <p class="mut">{relay(app)}</p>
  {:else if status?.phase === 'listening' && !status.traffic}
    <p class="mut">En attente de Dofus. Change de carte ou ouvre l'HDV si tu es déjà en jeu.</p>
  {:else if status?.phase === 'listening'}
    <p class="on">Dofus est écouté</p>
    {#each Object.entries(status.kamas) as [name, n] (name)}
      <div class="row"><span class="grow">{name}</span><span class="num">{kamas(n)} kamas</span></div>
    {/each}
    <div class="row"><span class="grow">Stock</span><span class={{ mut: !status.stock }}>{status.stock ? plural(status.stock, 'objet') : "ouvre l'HDV"}</span></div>
    {#if status.averages}<div class="row"><span class="grow">Prix moyens</span><span>{plural(status.averages, 'objet')}</span></div>{/if}
    {#if status.recent.length}<h3>Reçu dernièrement</h3>{/if}
    {#each status.recent as r, i (i)}
      <div class="row"><span class="grow text">{words[r.what]} : {r.what === 'offers' || r.what === 'crushed' ? '' : `${kamas(r.quantity)} × `}{r.name}<br /><span class="mut">{ago(r.at)}{r.what === 'crushed' ? `, ${plural(r.quantity, 'rune')}` : ''}</span></span>
        <span class="num">{kamas(r.price)}{r.what === 'crushed' ? ' %' : ''}</span></div>
    {/each}
  {/if}
  <p class="mut note">ModuloFus écoute sans rien envoyer, et rien ne quitte ton PC. Ankama peut voir ce type d'outil comme une infraction : à toi de décider.</p>
</Frame>

<style>
  p { margin: 6px 0; }
  ol { margin: 6px 0; padding-left: 20px; }
  .on { color: var(--ac); font-weight: 650; }
  .text { padding: 4px 0; }
  .note { margin-top: 10px; }
</style>
