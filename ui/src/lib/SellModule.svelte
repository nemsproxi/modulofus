<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Copied } from '../workshop'
  import { lotOf, priceOf, resale, whyNot } from './advice'
  import { copy, toast } from './CopyName.svelte'
  import { sells } from './demand'
  import Field from './Field.svelte'
  import { ago, kamas, parseCount } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import ListenHelp from './ListenHelp.svelte'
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

{#snippet last(c: Copied)}
  {let price = $derived(priceOf(c))}
  {#if price !== null}
    <button class="last" title="Copier de nouveau" aria-label={`Copier ${kamas(price)}, ${c.name}, ${lotOf(c)}`} onclick={() => copy(String(price))}>
      <span class="grow">{c.name}<br /><small>{lotOf(c)}, copié {ago(c.at)}</small></span><Icon name="copy" /><b class="num">{kamas(price)}</b></button>
  {:else}<div class="last no"><span class="grow">{c.name}<br /><small>{lotOf(c)}, {ago(c.at)}</small><br /><small class="warn">{whyNot(c)} : rien n'a été copié</small></span></div>{/if}
  {#if resale(c)}<p class={['verdict', { mut: c.standing !== 'best' }]}>{resale(c)!.long}</p>{/if}
  {#if sells(c.demand)}<p class={['verdict', c.demand!.verdict === 'slow' ? 'warn' : 'mut']}>{sells(c.demand)}</p>{/if}
{/snippet}

<Frame title="Prix à mettre" state={app} pinned={app.settings.panels.sell.pinned}>
  {#if !app.settings.panels.network.enabled}
    <p class="empty"><b>Il manque les prix exacts</b>C'est l'écoute réseau qui les donne.</p>
  {/if}
  <ListenHelp state={app} />
  {#if recent.length}
    {#key `${recent[0].item}-${recent[0].lot}-${recent[0].at}`}{@render last(recent[0])}{/key}
  {:else if app.settings.panels.network.enabled}
    <p class="empty"><b>{app.settings.copy_price ? "Clique sur un objet dans l'onglet Vente" : 'La copie est coupée'}</b>{app.settings.copy_price ? 'Son prix est copié tout seul, 1 kama sous le moins cher de la même quantité : il ne reste qu\'à coller.' : 'Active-la pour avoir le prix à coller à chaque clic dans l\'onglet Vente.'}</p>
  {/if}
  {#if recent.length > 1}
    <h3>Juste avant</h3>
    <div class="list">
      {#each recent.slice(1) as c (`${c.item}-${c.lot}`)}
        {let price = $derived(priceOf(c))}
        {#if price !== null}
          <button class="row go text" title="Copier de nouveau" aria-label={`Copier ${kamas(price)}, ${c.name}, ${lotOf(c)}`} onclick={() => copy(String(price))}><span class="grow">{c.name}<br /><span class="mut">{lotOf(c)}, {ago(c.at)}</span>{#if resale(c)}<br /><span class="mut">{resale(c)!.long}</span>{/if}</span><b class="num">{kamas(price)}</b></button>
        {:else}<div class="row text"><span class="grow">{c.name}<br /><span class="mut">{lotOf(c)}, {ago(c.at)}</span><br /><span class="warn">{whyNot(c)} : rien n'a été copié</span></span></div>{/if}
      {/each}
    </div>
  {/if}
  {#if recent.length}<p class="mut">1 kama sous le moins cher de la même quantité. Si c'est toi le moins cher, c'est ton prix.{recent.some((c) => c.lot === 1) ? ' Pour un équipement, le moins cher peut avoir de moins bons jets que le tien.' : ''}</p>{/if}
  <div class="row"><span class="grow">Copier le prix à chaque clic</span>
    <Switch label="Copier le prix à chaque clic" on={app.settings.copy_price} change={(on) => backend.invoke('set_copy_price', { on })} /></div>
  {#if recent.some((c) => c.standing)}<p class="mut">Changer un prix coûte la taxe à chaque fois. Tant que l'écart est plus petit qu'elle, mieux vaut attendre, sauf si rien ne part en 2 jours.</p>{/if}
  <div class="row"><span class="grow">Jamais sous ce % du prix moyen</span><Field label="Jamais sous ce % du prix moyen" value={String(app.settings.price_floor)} commit={floor} /></div>

  <SalesReview />
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .last { display: flex; align-items: center; gap: 8px; width: 100%; margin: 4px 0 8px; padding: 10px 12px; line-height: 1.3; background: var(--h); color: var(--hink); font-weight: 600; animation: arrive .2s ease-out; }
  .last:hover { filter: brightness(1.08); }
  .last b { font-size: 22px; font-weight: 600; }
  .last small { font-size: 13px; font-weight: 400; }
  .last :global(.ic) { width: 16px; height: 16px; }
  .no { background: var(--field); color: var(--ink); filter: none; }
  .text { min-height: 46px; line-height: 1.3; }
  .text b { font-size: 16px; font-weight: 600; }
  .verdict { margin: -2px 2px 8px; }
</style>
