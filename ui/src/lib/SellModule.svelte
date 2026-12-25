<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Copied } from '../workshop'
  import { lotOf, priceOf, whyNot } from './advice'
  import { copy, toast } from './CopyName.svelte'
  import Field from './Field.svelte'
  import { ago, kamas, parseCount } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import SalesReview from './SalesReview.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let recent = $state.raw<Copied[]>([])
  $effect(() => {
    void live.count
    void backend.invoke<Copied[]>('copy_status').then((r) => (recent = r ?? []))
  })
  function floor(text: string) {
    const percent = parseCount(text, 30, 100)
    if (percent === null) return false
    void backend.invoke('set_price_floor', { percent })
  }
</script>

<Frame title="Prix à mettre" state={app} pinned={app.settings.panels.sell.pinned}>
  <div class="row"><span class="grow">Copier le prix à chaque clic</span>
    <Switch label="Copier le prix à chaque clic" on={app.settings.copy_price} change={(on) => backend.invoke('set_copy_price', { on })} /></div>
  {#if !app.settings.panels.network.enabled}
    <p class="warn">Active l'<b>Écoute réseau</b> dans les réglages : c'est elle qui donne les prix exacts.</p>
  {:else if app.settings.copy_price}
    <p class="mut">Dans l'onglet Vente de l'HDV, clique sur un objet, puis colle : le prix est déjà copié, 1 kama sous le moins cher de la même quantité. Si c'est toi le moins cher, c'est ton prix.</p>
  {/if}
  <div class="row"><span class="grow">Jamais sous ce % du prix moyen</span><Field label="Jamais sous ce % du prix moyen" value={String(app.settings.price_floor)} commit={floor} /></div>

  <SalesReview />
  {#if recent.length}<h3>Derniers prix copiés</h3>{/if}
  {#each recent as c (`${c.item}-${c.lot}`)}
    {let price = $derived(priceOf(c))}
    <div class="row"><span class="grow text">{c.name}<br /><span class="mut">{lotOf(c)}, {ago(c.at)}</span>{#if price === null}<br /><span class="warn">{whyNot(c)} : rien n'a été copié</span>{/if}</span>
      {#if price !== null}<button class="to num" title="Copier de nouveau" aria-label={`Copier ${kamas(price)}, ${c.name}, ${lotOf(c)}`} onclick={() => copy(String(price))}>{kamas(price)}</button>{/if}</div>
  {/each}
  {#if recent.some((c) => c.lot === 1)}<p class="mut">Pour un équipement, le moins cher peut avoir de moins bons jets que le tien.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .text { padding: 5px 0; }
  .to { color: var(--ac); font-size: 16px; font-weight: 600; text-decoration: underline dotted; text-underline-offset: 3px; }
</style>
