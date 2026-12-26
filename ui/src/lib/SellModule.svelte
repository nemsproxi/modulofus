<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Copied } from '../workshop'
  import { doubtful, hold, lotOf, priceOf, resale, whyNot } from './advice'
  import { copy, say, SEND, toast } from './CopyName.svelte'
  import { sells, slow } from './demand'
  import Few from './Few.svelte'
  import Field from './Field.svelte'
  import { kamas, parseCount } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import { rivals } from './jets'
  import ListenHelp from './ListenHelp.svelte'
  import { changes } from './live.svelte'
  import SalesReview from './SalesReview.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let recent = $state.raw<Copied[]>([])
  /** Un personnage pas encore accepté n'est pas suivi : rien n'est copié pour lui. */
  let unsure = $derived(app.choosing ? app.candidates.length > 0 : !app.accounts.length && app.newWindows > 0)
  $effect(() => {
    void live.count
    void backend.invoke<Copied[]>('copy_status').then((r) => (recent = r ?? []))
  })
  function floor(text: string) {
    const percent = parseCount(text, 30, 100)
    if (percent === null) return false
    void backend.invoke('set_price_floor', { percent })
  }
  async function journal() {
    await navigator.clipboard.writeText(await backend.invoke<string>('diagnostic'))
    say('le journal', `. ${SEND}`)
  }
</script>

{#snippet last(c: Copied)}
  {let price = $derived(priceOf(c))}
  {let own = $derived(resale(c))}
  {let held = $derived(hold(c))}
  {#if price !== null}
    <button class={['last', { held: held || unsure }]} title="Copier de nouveau" aria-label={`Copier ${kamas(price)}, ${c.name}, ${lotOf(c)}`} onclick={() => copy(String(price))}>
      <span class="grow"><span class="cut">{c.name}</span><small>{lotOf(c)}</small></span><Icon name={held?.icon ?? 'copy'} /><b class="num">{kamas(price)}</b></button>
  {:else}<div class="last no"><span class="grow"><span class="cut">{c.name}</span><small>{lotOf(c)}</small><small class="warn">Rien de copié. {whyNot(c)}</small></span></div>{/if}
  <div class="verdict">{#if c.fair?.price}<button class="btn wide" title={`${rivals(c.fair)}. Copier ce prix`} onclick={() => copy(String(c.fair!.price))}><Icon name="copy" />Jets égaux<b class="num">{kamas(c.fair.price)}</b></button>
    {:else if doubtful(c)}<Icon name="alert" /><span class="warn grow" title={own?.long}>{doubtful(c)}</span>
    {:else if own}<span class="grow" title={own.long}>{own.short}</span>{/if}
    {#if slow(c.demand)}<span class="tag soft" title={sells(c.demand)}>{slow(c.demand)}</span>{/if}</div>
{/snippet}

{#snippet report()}<button class="report" title="À envoyer quand un prix n'est pas copié" onclick={journal}>Copier le journal</button>{/snippet}
<Frame title="Prix à mettre" state={app} pinned={app.settings.panels.sell.pinned}
  help="1 kama sous le moins cher de la même quantité, ou ton prix si c'est déjà toi. Changer un prix coûte la taxe à chaque fois : si l'écart est plus petit, attends. Pour un équipement, compare les jets." more={report}>
  {#if unsure}<p class="empty"><b>Personnages à confirmer</b>Sans ça, aucun prix n'est copié pour eux</p>
    <button class="btn main" onclick={() => backend.invoke('start_choice')}><Icon name="windows" />Choisir mes personnages</button>{/if}
  {#if !app.settings.panels.network.enabled && !app.settings.panels.screen.enabled}<p class="empty"><b>Il manque les prix exacts</b></p>{/if}
  {#if recent.length}
    {#key `${recent[0].item}-${recent[0].lot}-${recent[0].at}`}{@render last(recent[0])}{/key}
  {:else if !unsure && (app.settings.panels.network.enabled || app.settings.panels.screen.enabled)}
    <p class="empty"><b>{app.settings.copy_price ? "Clique sur un objet à vendre" : 'La copie est coupée'}</b></p>
  {/if}
  {#if !recent.length}<ListenHelp state={app} />{/if}
  {#if recent.length > 1}
    <h3>Juste avant</h3>
    <Few list={recent.slice(1)} most={4} by={(c) => `${c.item}-${c.lot}`}>
      {#snippet children(c)}
        {let price = $derived(priceOf(c))}
        {#if price !== null}
          <button class="row go two text" title="Copier de nouveau" aria-label={`Copier ${kamas(price)}, ${c.name}, ${lotOf(c)}`} onclick={() => copy(String(price))}><span class="grow"><span class="top"><span class="cut">{c.name}</span>{' '}<span class="mut">×{kamas(c.lot!)}</span></span>{#if doubtful(c)}<span class="warn cut">{doubtful(c)}</span>{:else if resale(c)}<span class="mut cut" title={resale(c)!.long}>{resale(c)!.short}</span>{/if}</span><b class="num">{kamas(price)}</b></button>
        {:else}<div class="row two text"><span class="grow"><span class="top"><span class="cut">{c.name}</span>{#if c.lot}{' '}<span class="mut">×{kamas(c.lot)}</span>{/if}</span><span class="warn cut" title="Rien n'a été copié">{whyNot(c)}</span></span><span class="mut">rien</span></div>{/if}
      {/snippet}
    </Few>
  {/if}

  <SalesReview />
  <div class="row"><span class="grow">Copie automatique</span>
    <Switch label="Copier le prix à chaque clic" on={app.settings.copy_price} change={(on) => backend.invoke('set_copy_price', { on })} /></div>
  <div class="row" title="Te prévient si le moins cher est sous ce % du prix moyen"><span class="grow">Alerte sous (%)</span><Field label="Alerte sous ce % du prix moyen" value={String(app.settings.price_floor)} commit={floor} /></div>
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .report { margin-top: 6px; color: var(--mut); text-decoration: underline; text-underline-offset: 3px; }
  .report:hover { color: var(--ink); }
  .last { display: flex; align-items: center; gap: 8px; width: 100%; margin: 4px 0 0; padding: 10px 12px; line-height: 1.3; background: var(--h); color: var(--hink); font-weight: 600; animation: arrive .2s ease-out; }
  .last:hover { filter: brightness(1.08); }
  .last b { font-size: 22px; font-weight: 600; }
  .last small { display: block; font-size: 13px; font-weight: 400; }
  .warn { padding: 0; }
  .last :global(.ic) { width: 16px; height: 16px; }
  :is(.no, .held) { background: var(--field); color: var(--ink); filter: none; }
  .held:hover { background: var(--lift); filter: none; }
  .text b { font-size: 16px; font-weight: 600; }
  /* Toujours la même hauteur : ce qui suit ne bouge pas d'un objet à l'autre. */
  .verdict { display: flex; align-items: center; gap: 6px; min-height: 38px; }
  .verdict + h3 { margin-top: 4px; }
  .verdict > :global(.ic) { color: var(--warn); }
  .verdict .btn { flex: 1; margin: 0; }
  .top { display: flex; gap: 6px; }
  .top .mut { flex: none; }
  .verdict :global(.ic) { width: 17px; height: 17px; }
</style>
