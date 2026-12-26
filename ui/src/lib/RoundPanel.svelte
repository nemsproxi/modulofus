<script lang="ts">
  import { type AppState, backend } from '../api'
  import type { Fair, Round } from '../workshop'
  import CopyName from './CopyName.svelte'
  import Few from './Few.svelte'
  import { kamas, plural } from './format'
  import Icon from './Icon.svelte'
  import { jets } from './jets'
  import ItemPic from './ItemPic.svelte'
  import Line from './Line.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { old } from './marks'
  import { left, take, worth } from './round'

  /** Tournée en cours : l'objet dont le nom est copié, les lots à prendre, puis la suite. */
  let { round, state: app, bump, stopped }: { round: Round; state: AppState; bump: () => void; /** Le joueur l'arrête : rien ne s'enchaîne. */ stopped?: () => void } = $props()
  let now = $derived(round.legs[0])
  let rest = $derived(left(round.legs))
  let fair = $state.raw<Fair[] | null>(null)
  $effect(() => {
    const [id, who] = [now.item.id, round.who]
    fair = null
    if (who && now.item.equipment) void backend.invoke<Fair[]>('gear_worth', { id, who }).then((f) => { if (id === now.item.id) fair = f })
  })
  const run = (command: string, args = {}) => backend.invoke(command, args).then(bump)
</script>

<section aria-label="Tournée">
  {#key now.item.id}<div class="now" data-testid="round" role="status">
    <ItemPic icon={now.item.icon} size={48} />
    <span class="grow">{#if round.who}<span class="who cut">{round.who}</span>{/if}<b class="name cut" title={now.item.name}><CopyName name={now.item.name} /></b>
      {#if round.kind === 'check'}<span class="was">{now.total === null ? 'Prix inconnu' : `Avant : ${worth(now)}`}</span>{:else if jets(fair)}<span class="was cut" title={jets(fair)}>Jets égaux : {jets(fair).split(', vu ')[0]}</span>{/if}</span>
    {#if now.quantity}<b class="num">×{kamas(now.quantity)}</b>{/if}
    {#if now.lots.length}<span class="lots">{#each now.lots as lot (lot.size)}<span class="lot"><b>{take(now, lot)}</b>{#if lot.price !== null}<span class="num">{now.estimated ? '≈ ' : ''}{kamas(lot.price)}</span>{/if}</span>{/each}</span>{/if}
  </div>{/key}
  <div class="steer">
    <button class="btn" onclick={() => run('round_skip')}><Icon name="skip" />Passer</button>
    <button class="btn" onclick={() => { stopped?.(); void run('round_stop') }}><Icon name="stop" />Arrêter</button>
  </div>
  {#if !app.settings.panels.network.enabled && !app.settings.panels.screen.enabled}<ListenHelp state={app} />{/if}
  {#if round.legs.length > 1}
    <div class="head"><h3>Ensuite</h3>{#if round.kind === 'check'}<span class="mut num">{plural(round.legs.length - 1, 'prix', 'prix')}</span>{:else if rest}<span class="mut num">Total {rest}</span>{/if}</div>
    <Few list={round.legs.slice(1)} most={5} by={(l) => l.item.id}>
      {#snippet children(l)}
        <Line icon={l.item.icon} name={l.item.name} count={l.quantity ? `×${kamas(l.quantity)}` : ''} value={worth(l)} marks={[old(l.old)]} run={() => run('round_take', { id: l.item.id })} />
      {/snippet}
    </Few>
  {/if}
</section>

<style>
  .now { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; margin: 4px -12px 0; padding: 12px; background: var(--h); color: var(--hink); animation: arrive .18s ease-out; }
  /* « Passer » reste sous la souris d'un objet à l'autre. */
  .grow { display: grid; align-content: center; min-height: 62px; line-height: 1.2; }
  .who { display: block; font-size: 13px; }
  .was { display: block; margin-top: 2px; font-size: 15px; font-variant-numeric: tabular-nums; }
  .now b { font-size: 22px; font-weight: 700; }
  .now .name { font-size: 18px; }
  .now :global(.pic) { color: inherit; }
  .now :global(.copy) { display: block; max-width: 100%; overflow: hidden; text-overflow: ellipsis; text-decoration-color: currentColor; }
  .now :global(.copy:hover) { color: inherit; text-decoration-style: solid; }
  .lots { flex-basis: 100%; display: flex; flex-wrap: wrap; gap: 4px; }
  .lot { flex: 1 1 auto; display: flex; align-items: baseline; justify-content: space-between; gap: 10px; padding: 5px 10px; background: var(--hink); color: var(--h); }
  .now .lot b { font-size: 16px; font-weight: 600; white-space: nowrap; }
  .lot .num { font-size: 15px; }
  .steer { display: grid; grid-template-columns: 1fr 1fr; gap: 2px; margin: 6px 0; }
  .steer .btn { display: flex; align-items: center; justify-content: center; gap: 8px; background: var(--field); border-color: transparent; }
  .steer .btn:hover { background: var(--lift); }
</style>
