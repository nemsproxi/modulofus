<script lang="ts">
  import { onMount } from 'svelte'
  import { backend, type AppState } from '../api'
  import { left, perHour, type Desk, type Session } from './desk'
  import { parsePrice, signed } from './format'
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
  let past = $derived(sessions.filter((s) => s.endedAt !== null).reverse())

  onMount(() => {
    const tick = setInterval(() => (now = Date.now() / 1000), 1000)
    return () => clearInterval(tick)
  })
  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => { sessions = d?.sessions ?? []; now = Date.now() / 1000 })
  })
  async function change(change: unknown) {
    error = ''
    try { await backend.invoke('desk_change', { change }) } catch (e) { error = String(e) }
    live.bump()
    return !error
  }
  async function submit(e: SubmitEvent) {
    e.preventDefault()
    const kamas = amount.trim() === '0' ? 0 : parsePrice(amount)
    if (kamas === null || kamas === undefined) { error = 'Montant illisible. Exemples : 250000, 12k, 1,5m'; return }
    if (await change(open ? { endSession: { kamas } } : { startSession: { kamas, text: text.trim() } })) amount = text = ''
  }
  const hourly = (s: Session) => perHour(s.before, s.after!, s.endedAt! - s.startedAt)
  const date = (at: number) => new Date(at * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short' })
</script>

<Frame title="Session" state={app} pinned={app.settings.panels.session.pinned}>
  <form onsubmit={submit}>
    {#if open}
      <div class="row"><span class="grow">{open.text || 'En cours'}</span><b class="num">{left(now - open.startedAt)}</b></div>
      <label class="row"><span class="grow">Kamas maintenant</span><input inputmode="decimal" autocomplete="off" aria-label="Kamas maintenant" bind:value={amount} /></label>
      <button class="btn">Terminer</button>
    {:else}
      <label class="row"><span class="grow">Activité</span><input autocomplete="off" aria-label="Activité" placeholder="facultatif" maxlength="200" bind:value={text} /></label>
      <label class="row"><span class="grow">Kamas au départ</span><input inputmode="decimal" autocomplete="off" aria-label="Kamas au départ" bind:value={amount} /></label>
      <button class="btn">Démarrer</button>
    {/if}
  </form>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#each past as s (s.startedAt)}
    {let rate = $derived(hourly(s))}
    <div class="row"><span class="grow text">{s.text || 'Session'}<span class="mut">, {date(s.startedAt)}, {left(s.endedAt! - s.startedAt)}</span><br />
        <span class={['num', { gain: s.after! > s.before }]}>{signed(s.after! - s.before)} kamas</span>{#if rate !== null}<span class="mut">, {signed(rate)} par heure</span>{/if}</span>
      <button class="mut link" aria-label={`Retirer : ${s.text || 'Session'} du ${date(s.startedAt)}`} title="Retirer" onclick={() => change({ removeSession: s.startedAt })}>✕</button></div>
  {/each}
</Frame>

<style>
  input { width: 112px; }
  .btn { margin: 8px 0; }
  .gain { color: var(--ac); }
  .text { padding: 5px 0; }
</style>
