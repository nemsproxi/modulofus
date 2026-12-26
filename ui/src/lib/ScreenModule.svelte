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
  {:else}<p class="mut">Survole un objet ou fais défiler la liste de l'HDV : les prix s'enregistrent tout seuls.</p>{/if}
  <div class="row"><span class="grow">Petite fenêtre au survol</span>
    <Switch label="Petite fenêtre au survol" on={app.settings.glance} change={(on) => backend.invoke('set_glance', { on })} /></div>
  {#if status}
    <h3>Derniers objets lus</h3>
    <div class="list">
      {#each status.recent as r (`${r.id}${r.market}`)}
        <button class="row go" title="Ouvrir sa fiche" onclick={() => backend.invoke('open_on', { id: 'craft', target: String(r.id) })}><span class="grow"><span>{r.name}</span><br />
            <span class="mut">{[r.average !== null && `moyen ${kamas(r.average)}`, r.offers.length && offers(r.offers)].filter(Boolean).join(', ') || 'reconnu, prix pas encore sûr'}</span></span>
          <span class="mut num">{ago(r.at)}</span></button>
      {:else}<p class="empty"><b>Rien encore</b>Survole un objet dans Dofus.</p>{/each}
    </div>
    {#if status.trades}<p class="mut">Achats et ventes notés depuis le chat : {kamas(status.trades)}</p>{/if}
  {/if}
  <details><summary>Ce qui est lu</summary>
    <p class="mut">L'image de tes fenêtres Dofus. Au survol d'un objet, son prix moyen. Dans la liste de l'HDV, beaucoup de prix d'un coup. Sur une fiche, ses offres et ton stock. Dans le chat, tes achats et tes ventes, si l'heure y est affichée.</p></details>
  <details><summary>Un objet n'est pas reconnu ?</summary>
    <p class="mut">Survole-le deux secondes, puis copie ce que ModuloFus a lu. Le texte peut contenir des messages du chat.</p>
    <div class="buttons"><button class="btn" onclick={text}>Copier le texte lu</button></div></details>
  {#if toast.text}<p class="toast" role="status">{toast.text.slice(0, 60)}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  .go { min-height: 46px; line-height: 1.3; }
</style>
