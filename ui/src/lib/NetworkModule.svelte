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

<Frame title="Écoute réseau" state={app} pinned={app.settings.panels.network.pinned}>
  {#if status?.phase === 'missing'}
    <p>Pour écouter Dofus, il faut <b>Npcap</b>, un pilote gratuit, à installer une seule fois.</p>
    <ol>
      <li>Clique sur « Installer Npcap » : ModuloFus le prend sur le site officiel et l'ouvre.</li>
      <li>Accepte la demande de Windows, puis garde les options proposées.</li>
      <li>C'est tout : l'écoute démarre toute seule.</li>
    </ol>
    <button class="btn main" disabled={busy} onclick={install}><Icon name="update" />{busy ? 'Téléchargement…' : 'Installer Npcap'}</button>
    {#if error}<p class="warn" role="alert">{error}</p><div class="buttons"><button class="btn" onclick={() => openSite('https://npcap.com/#download')}>Ouvrir la page de Npcap</button></div>{/if}
  {:else if status?.phase === 'failed'}
    <p class="warn" role="alert">{status.error}</p>
  {:else if status?.phase === 'listening' && status.lost}
    <p class="warn" role="alert">{LOST}</p>
    <p class="mut">{relay(app)}</p>
  {:else if status?.phase === 'listening' && !status.traffic}
    <p class="empty"><b>En attente de Dofus</b>Si tu es déjà en jeu, change de carte ou ouvre l'HDV.</p>
  {:else if status?.phase === 'listening'}
    <p class="on"><Icon name="check" />Dofus est écouté</p>
    <div class="tiles">
      <div><span>Ton stock</span><b>{status.stock ? plural(status.stock, 'objet') : "ouvre l'HDV"}</b></div>
      {#if status.averages}<div><span>Prix moyens</span><b>{plural(status.averages, 'objet')}</b></div>{/if}
    </div>
    {#each Object.entries(status.kamas) as [name, n] (name)}
      <div class="line"><span class="grow">{name}</span><span class="num">{kamas(n)} kamas</span></div>
    {/each}
    {#if status.recent.length}
      <details><summary>Reçu dernièrement</summary>
        {#each status.recent as r, i (i)}
          <div class="line"><span class="grow">{words[r.what]} : {r.what === 'offers' || r.what === 'crushed' ? '' : `${kamas(r.quantity)} × `}{r.name}<br /><span class="mut">{ago(r.at)}{r.what === 'crushed' ? `, ${plural(r.quantity, 'rune')}` : ''}</span></span>
            <span class="num">{kamas(r.price)}{r.what === 'crushed' ? ' %' : ''}</span></div>
        {/each}
      </details>
    {/if}
  {/if}
  <p class="mut note">ModuloFus écoute sans rien envoyer, et rien ne quitte ton PC. Ankama peut voir ce type d'outil comme une infraction : à toi de décider.</p>
</Frame>

<style>
  p { margin: 6px 0; }
  ol { margin: 6px 0; padding-left: 20px; }
  .on { display: flex; align-items: center; gap: 6px; font-weight: 600; }
  .on :global(.ic) { width: 16px; height: 16px; stroke-width: 2.6; }
  .line { display: flex; align-items: center; gap: 10px; min-height: 28px; line-height: 1.3; }
  details .line { min-height: 42px; }
  .note { margin-top: 10px; }
</style>
