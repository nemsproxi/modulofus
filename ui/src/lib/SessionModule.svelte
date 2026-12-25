<script lang="ts">
  import { onMount } from 'svelte'
  import { backend, type AppState } from '../api'
  import { left, perHour, type Desk, type Session } from './desk'
  import type { Purse } from '../workshop'
  import { kamas as format, parsePrice, signed } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let sessions = $state.raw<Session[]>([])
  let now = $state(Date.now() / 1000)
  let text = $state('')
  let amount = $state('')
  let error = $state('')
  let open = $derived(sessions.at(-1)?.endedAt === null ? sessions.at(-1)! : null)
  let purse = $state.raw<Purse | null>(null)
  let typing = $state(false)
  /** Les kamas arrivent du jeu : rien à taper. */
  let known = $derived(app.settings.panels.network.enabled && !!purse?.heard.length)
  let auto = $derived(open ? !!open.auto : known && !typing)
  let total = $derived(purse?.hands.reduce((sum, h) => sum + h.kamas, 0) ?? 0)
  let won = $derived(purse?.run ? purse.run.after - purse.run.before : 0)
  let waiting = $derived(app.accounts.flatMap((a) => (a.name && !purse?.heard.includes(a.name) ? [a.name] : [])))
  let past = $derived(sessions.filter((s) => s.endedAt !== null).reverse())

  onMount(() => {
    const tick = setInterval(() => (now = Date.now() / 1000), 1000)
    return () => clearInterval(tick)
  })
  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => { sessions = d?.sessions ?? []; now = Date.now() / 1000 })
    void backend.invoke<Purse>('purse_get').then((p) => (purse = p ?? null))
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
  {#if s.auto && sold}<div class="mut">Vendu en HDV pendant ce temps : {format(sold)}, versés en banque</div>{/if}
{/snippet}

<Frame title="Session" state={app} pinned={app.settings.panels.session.pinned}>
  <form onsubmit={submit}>
    {#if open && auto}
      {let rate = $derived(perHour(0, won, now - open.startedAt))}
      <div class="row"><span class="grow">{open.text || 'En cours'}</span><b class="num">{left(now - open.startedAt)}</b></div>
      <p class="sum" data-testid="won"><b>{won < 0 ? 'Dépensé' : 'Gagné'}</b><b class="num">{signed(won)} kamas</b></p>
      {#if rate !== null}<p class="mut">{signed(rate)} par heure</p>{/if}
      {#each purse?.run?.gains.filter(([, n]) => n) ?? [] as [name, n] (name)}
        <div class="row"><span class="grow">{name}</span><span class="num">{signed(n)}</span></div>
      {/each}
      {#if waiting.length}<p class="mut">Pas encore suivi : {waiting.join(', ')}. Compté dès le prochain changement de kamas.</p>{/if}
      {@render sales(open)}
      <button class="btn">Terminer</button>
    {:else if open}
      <div class="row"><span class="grow">{open.text || 'En cours'}</span><b class="num">{left(now - open.startedAt)}</b></div>
      <label class="row"><span class="grow">Kamas maintenant</span><input inputmode="decimal" autocomplete="off" aria-label="Kamas maintenant" bind:value={amount} /></label>
      <button class="btn">Terminer</button>
    {:else}
      <label class="row"><span class="grow">Activité</span><input autocomplete="off" aria-label="Activité" placeholder="facultatif" maxlength="200" bind:value={text} /></label>
      {#if auto}
        <p class="mut">Tes kamas se comptent tout seuls. <button type="button" class="small-link" onclick={() => (typing = true)}>Les taper moi-même</button></p>
      {:else}<label class="row"><span class="grow">Kamas au départ</span><input inputmode="decimal" autocomplete="off" aria-label="Kamas au départ" bind:value={amount} /></label>
        {#if !app.settings.panels.network.enabled}<p class="mut">Avec l'<b>Écoute réseau</b> (dans les réglages), tes kamas se comptent tout seuls.</p>{/if}{/if}
      <button class="btn">Démarrer</button>
    {/if}
  </form>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if purse?.hands.length}
    <h3>Tes kamas</h3>
    {#each purse.hands as h (h.name)}
      <div class="row"><span class="grow">{h.name}{#if h.today}<span class="mut">, {signed(h.today)} aujourd'hui</span>{/if}</span><span class="num">{format(h.kamas)}</span></div>
    {/each}
    {#if purse.hands.length > 1}<p class="sum"><b>Total</b><b class="num">{format(total)}</b></p>{/if}
    <h3>Jour par jour</h3>
    {#each purse.days as d (d.at)}
      <div class="row"><span class="grow">{weekday(d.at)}</span><span class={['num', { gain: d.gain > 0 }]}>{signed(d.gain)}</span></div>
    {/each}
    <p class="mut">Kamas portés par tes personnages. L'argent des ventes et ce que tu mets en banque n'y sont pas.</p>
  {/if}
  {#if past.length}<h3>Sessions</h3>{/if}
  {#each past as s (s.startedAt)}
    {let rate = $derived(hourly(s))}
    <div class="row"><span class="grow text">{s.text || 'Session'}<span class="mut">, {date(s.startedAt)}, {left(s.endedAt! - s.startedAt)}</span><br />
        <span class={['num', { gain: s.after! > s.before }]}>{signed(s.after! - s.before)} kamas</span>{#if rate !== null}<span class="mut">, {signed(rate)} par heure</span>{/if}{@render sales(s)}</span>
      <button class="mut link" aria-label={`Retirer : ${s.text || 'Session'} du ${date(s.startedAt)}`} title="Retirer" onclick={() => change({ removeSession: s.startedAt })}>✕</button></div>
  {/each}
</Frame>

<style>
  input { width: 112px; }
  .btn { margin: 8px 0; }
  p { margin: 6px 0; }
  .gain { color: var(--ac); }
  .text { padding: 5px 0; }
</style>
