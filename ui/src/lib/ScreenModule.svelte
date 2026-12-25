<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { ScreenStatus } from '../workshop'
  import { copy, toast } from './CopyName.svelte'
  import { ago, kamas } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let status = $state.raw<ScreenStatus | null>(null)
  $effect(() => {
    void live.count
    void backend.invoke<ScreenStatus>('screen_status').then((s) => (status = s))
  })
  const offers = (list: [number, number | null][]) => list.map(([lot, price]) => `${kamas(lot)} : ${price === null ? 'aucune offre' : kamas(price)}`).join(', ')
  const text = async () => copy((await backend.invoke<string>('screen_text')) || 'rien', '. Colle-le dans la conversation avec Claude')
</script>

<Frame title="Lecture automatique" state={app} pinned={app.settings.panels.screen.pinned}>
  {#if status?.error}<p class="warn" role="alert">{status.error}</p>
  {:else}<p class="mut">ModuloFus lit l'image de tes fenêtres Dofus. Survole un objet pour son prix moyen, fais défiler la liste de l'HDV pour en relever beaucoup d'un coup, ouvre une fiche pour ses offres et ton stock : tout s'enregistre seul. Tes achats et tes ventes se lisent dans le chat, si l'heure y est affichée.</p>{/if}
  <div class="row"><span class="grow">Petite fenêtre au survol</span>
    <Switch label="Petite fenêtre au survol" on={app.settings.glance} change={(on) => backend.invoke('set_glance', { on })} /></div>
  {#if status}
    <h3>Derniers objets lus</h3>
    {#each status.recent as r (`${r.id}${r.market}`)}
      <div class="row"><button class="grow link text" onclick={() => backend.invoke('open_on', { id: 'craft', target: String(r.id) })}><span>{r.name}</span><br />
          <span class="mut">{[r.average !== null && `moyen ${kamas(r.average)}`, r.offers.length && offers(r.offers)].filter(Boolean).join(', ') || 'reconnu, prix pas encore sûr'}</span></button>
        <span class="mut">{ago(r.at)}</span></div>
    {:else}<p class="mut">Rien encore. Survole un objet dans Dofus.</p>{/each}
    {#if status.trades}<p class="mut">Achats et ventes notés depuis le chat : {kamas(status.trades)}</p>{/if}
  {/if}
  <h3>Un objet n'est pas reconnu ?</h3>
  <p class="mut">Survole-le deux secondes, puis copie ce que ModuloFus a lu. Le texte peut contenir des messages du chat.</p>
  <div class="buttons"><button class="btn" onclick={text}>Copier le texte lu</button></div>
  {#if toast.text}<p class="toast" role="status">{toast.text.slice(0, 60)}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  .text { padding: 4px 0; }
</style>
