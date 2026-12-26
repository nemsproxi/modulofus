<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { ScreenStatus } from '../workshop'
  import { copy, toast } from './CopyName.svelte'
  import Few from './Few.svelte'
  import { ago, kamas, plural } from './format'
  import Frame from './Frame.svelte'
  import Line from './Line.svelte'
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

<Frame title="Lecture automatique" state={app} pinned={app.settings.panels.screen.pinned}
  help="ModuloFus lit l'image de tes fenêtres Dofus : l'objet survolé, la liste de l'HDV, une fiche ouverte, et le chat si l'heure y est affichée. Tout s'enregistre seul.">
  {#if status?.error}<p class="warn" role="alert">{status.error}</p>{/if}
  <div class="row"><span class="grow">Prix au survol</span>
    <Switch label="Petite fenêtre au survol" on={app.settings.glance} change={(on) => backend.invoke('set_glance', { on })} /></div>
  {#if status && !status.recent.length}<p class="empty"><b>Survole un objet dans Dofus</b></p>{/if}
  {#if status?.recent.length}
    <details><summary>Derniers objets lus</summary>
      <Few list={status.recent} most={5} by={(r) => `${r.id}${r.market}`}>
        {#snippet children(r)}
          <Line name={r.name} run={() => backend.invoke('open_on', { id: 'craft', target: String(r.id) })} value={r.average === null ? '' : `≈ ${kamas(r.average)}`}
            line={(r.offers.length && offers(r.offers)) || (r.average === null ? 'prix pas encore sûr' : ago(r.at))} />
        {/snippet}
      </Few>
      {#if status.trades}<p class="mut">{plural(status.trades, 'achat ou vente', 'achats et ventes')} dans le chat</p>{/if}
    </details>
  {/if}
  <details><summary>Objet pas reconnu ?</summary>
    <p class="mut">Survole-le 2 secondes, puis copie. Peut contenir des messages du chat.</p>
    <div class="buttons"><button class="btn" onclick={text}>Copier le texte lu</button></div></details>
  {#if toast.text}<p class="toast" role="status">{toast.text.slice(0, 60)}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
</style>
