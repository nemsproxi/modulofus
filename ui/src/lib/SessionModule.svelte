<script lang="ts">
  import { backend, type AppState } from '../api'
  import { left, perHour, type Desk, type Session } from './desk'
  import type { Fortune, Purse } from '../workshop'
  import { ago, kamas as format, parsePrice, signed } from './format'
  import Few from './Few.svelte'
  import FortuneView from './FortuneView.svelte'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import ListenHelp from './ListenHelp.svelte'
  import { changes, clock } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let sessions = $state.raw<Session[]>([])
  const time = clock()
  let now = $derived(time.now)
  let text = $state('')
  let amount = $state('')
  let error = $state('')
  let open = $derived(sessions.at(-1)?.endedAt === null ? sessions.at(-1)! : null)
  let purse = $state.raw<Purse | null>(null)
  let fortune = $state.raw<Fortune | null>(null)
  let typing = $state(false)
  /** Les kamas arrivent du jeu : rien à taper. */
  let known = $derived(app.settings.panels.network.enabled && !!purse?.heard.length)
  let auto = $derived(open ? !!open.auto : known && !typing)
  let asleep = $derived(purse?.asleep ?? [])
  let total = $derived([...(purse?.hands ?? []), ...asleep].reduce((sum, h) => sum + h.kamas, 0))
  let won = $derived(purse?.run ? purse.run.after - purse.run.before : 0)
  let waiting = $derived(app.accounts.flatMap((a) => (a.name && !purse?.heard.includes(a.name) ? [a.name] : [])))
  let past = $derived(sessions.filter((s) => s.endedAt !== null).reverse())

  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => { sessions = d?.sessions ?? []; time.set() })
    void backend.invoke<Purse>('purse_get').then((p) => (purse = p ?? null))
    void backend.invoke<Fortune | null>('fortune_get').then((f) => (fortune = f ?? null))
  })
  async function change(change: unknown) {
    error = ''
    try { await backend.invoke('desk_change', { change }) } catch (e) { error = String(e) }
    live.bump()
    return !error
  }
  async function submit(e: SubmitEvent) {
    e.preventDefault()
    if (auto) {
      const run = purse?.run
      if (open && !run) return
      await change(run ? { endSession: { kamas: run.after, before: run.before } } : { startSession: { kamas: total, text: text.trim(), auto: true } })
      text = ''
      return
    }
    const kamas = amount.trim() === '0' ? 0 : parsePrice(amount)
    if (kamas === null || kamas === undefined) { error = 'Montant illisible. Exemples : 250000, 12k, 1,5m'; return }
    if (await change(open ? { endSession: { kamas } } : { startSession: { kamas, text: text.trim() } })) amount = text = ''
  }
  const hourly = (s: Session) => perHour(s.before, s.after!, s.endedAt! - s.startedAt)
  const weekday = (at: number) => new Date(at * 1000).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'short' })
  const date = (at: number) => new Date(at * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short' })
</script>

{#snippet sales(s: Session)}
  {let sold = $derived(purse?.sold[s.startedAt])}
  {#if s.auto && sold}<div class="mut">Vendu en HDV : {format(sold)}</div>{/if}
{/snippet}

{#snippet timing()}
  <form onsubmit={submit}>
    {#if open && auto}
      {let rate = $derived(perHour(0, won, now - open.startedAt))}
      <p class="grand" data-testid="won">{won < 0 ? 'Dépensé' : 'Gagné'}{#key won}<b class="num">{signed(won)} kamas</b>{/key}</p>
      <p class="mut">{open.text || 'En cours'}, {left(now - open.startedAt)}{rate !== null ? `, ${signed(rate)} par heure` : ''}</p>
      {#each purse?.run?.gains.filter(([, n]) => n) ?? [] as [name, n] (name)}
        <div class="row"><span class="grow">{name}</span><span class="num">{signed(n)}</span></div>
      {/each}
      {#if waiting.length}<p class="mut" title="Comptés dès leur prochain changement de kamas">Pas encore comptés : {waiting.join(', ')}</p>{/if}
      {@render sales(open)}
      <button class="btn wide"><Icon name="stop" />Terminer</button>
    {:else if open}
      <p class="grand">{open.text || 'En cours'}<b class="num">{left(now - open.startedAt)}</b></p>
      <div class="fields one"><label>Kamas maintenant<input inputmode="decimal" autocomplete="off" aria-label="Kamas maintenant" bind:value={amount} /></label></div>
      <button class="btn main">Terminer</button>
    {:else}
      <div class="head"><h3>Nouvelle session</h3>{#if auto}<button type="button" class="small-link" onclick={() => (typing = true)}>Taper mes kamas</button>{/if}</div>
      <div class={['start', { auto }]}>
        <input autocomplete="off" aria-label="Activité" placeholder={auto ? 'Donjons, récolte…' : 'Activité'} maxlength="200" bind:value={text} />
        {#if !auto}<input inputmode="decimal" autocomplete="off" aria-label="Kamas au départ" placeholder="Kamas au départ" bind:value={amount} />{/if}
        <button class="btn main"><Icon name="play" />Démarrer</button>
      </div>
      {#if !auto && !app.settings.panels.network.enabled}<ListenHelp state={app} />{/if}
    {/if}
  </form>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
{/snippet}

<Frame title="Session" state={app} pinned={app.settings.panels.session.pinned}
  help="Session : kamas portés, sans l'argent des ventes ni la banque. Fortune : kamas, objets et ventes en cours, après taxe, sans ce que tu portes. Le jeu ne dit pas combien de kamas tu as en banque. ≈ : des prix sont anciens ou inconnus. En pointillé : jours sans relevé.">
  <!-- En cours, la session d'abord ; sinon la fortune, et de quoi démarrer dessous. -->
  {#if open}{@render timing()}{/if}
  {#if fortune}<FortuneView {fortune} />{/if}
  {#if !open}{@render timing()}{/if}
  {#if purse && purse.hands.length + asleep.length}
    <h3>Tes kamas</h3>
    <div class="list">
      {#each purse.hands as h (h.name)}
        <div class="row"><span class="grow">{h.name}{#if h.today}<span class={['today', h.today > 0 ? 'gain' : 'mut']} title="Aujourd'hui">{signed(h.today)}</span>{/if}</span><span class="num">{format(h.kamas)}</span></div>
      {/each}
      {#each asleep as h (h.name)}
        <div class="row"><span class="grow">{h.name} <span class="mut">{ago(h.at)}</span></span><span class="num">{format(h.kamas)}</span>
          <button class="x" aria-label={`Retirer : ${h.name}`} title="Retirer" onclick={() => backend.invoke('purse_forget', { name: h.name })}><Icon name="close" /></button></div>
      {/each}
    </div>
    {#if purse.hands.length + asleep.length > 1 && !fortune}<p class="sum"><b>Total</b><b class="num">{format(total)}</b></p>{/if}
    <details><summary>Jour par jour</summary>
      {#each purse.days as d (d.at)}
        <div class="row"><span class="grow">{weekday(d.at)}</span><span class={['num', { gain: d.gain > 0 }]}>{signed(d.gain)}</span></div>
      {/each}
    </details>
  {/if}
  {#if past.length}
    <h3>Sessions passées</h3>
    <Few list={past} most={4} by={(s) => s.startedAt}>
      {#snippet children(s)}
        {let rate = $derived(hourly(s))}
        <div class="row two"><span class="grow text">{s.text || 'Session'}<br /><span class="mut">{date(s.startedAt)}, {left(s.endedAt! - s.startedAt)}</span>{@render sales(s)}</span>
          <span class="num right"><b class={{ gain: s.after! > s.before }}>{signed(s.after! - s.before)}</b>{#if rate !== null}<br /><span class="mut">{signed(rate)} / h</span>{/if}</span>
          <button class="x" aria-label={`Retirer : ${s.text || 'Session'} du ${date(s.startedAt)}`} title="Retirer" onclick={() => change({ removeSession: s.startedAt })}><Icon name="close" /></button></div>
      {/snippet}
    </Few>
  {/if}
</Frame>

<style>
  form { margin-bottom: 8px; }
  .today { margin-left: 8px; font-size: 13px; }
  .one { grid-template-columns: 1fr; }
  .start { display: flex; flex-wrap: wrap; gap: 6px; margin: 6px 0; }
  .start input { flex: 1 1 100px; height: 42px; }
  .start .btn { flex: 1 0 auto; width: auto; margin: 0; }
  .start.auto .btn { flex-grow: 0; }
  .gain { color: var(--ac); }
  .row b { font-weight: 600; }
  .text { padding: 5px 0; }
  .right { text-align: right; line-height: 1.3; }
</style>
