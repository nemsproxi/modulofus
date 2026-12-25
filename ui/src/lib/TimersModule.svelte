<script lang="ts">
  import { onMount } from 'svelte'
  import { backend, type AppState } from '../api'
  import { left, parseDuration, type Desk } from './desk'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let desk = $state.raw<Desk | null>(null)
  let now = $state(Date.now() / 1000)
  let text = $state('')
  let duration = $state('')
  let error = $state('')

  onMount(() => {
    const tick = setInterval(() => (now = Date.now() / 1000), 1000)
    return () => clearInterval(tick)
  })
  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => { desk = d; now = Date.now() / 1000 })
  })
  async function change(change: unknown) {
    error = ''
    try { await backend.invoke('desk_change', { change }) } catch (e) { error = String(e) }
    live.bump()
    return !error
  }
  async function add(e: SubmitEvent) {
    e.preventDefault()
    const seconds = parseDuration(duration)
    if (seconds === null) { error = 'Durée illisible. Exemples : 45 (minutes), 1h30, 90s'; return }
    if (await change({ addTimer: { text: text.trim() || 'Minuteur', seconds } })) text = duration = ''
  }
</script>

<Frame title="Minuteurs" state={app} pinned={app.settings.panels.timers.pinned}>
  {#each desk?.timers ?? [] as t (t.id)}
    <div class="row">
      <span class="grow">{t.text}</span>
      {#if t.endsAt !== null}
        <b class="num">{left(t.endsAt - now)}</b>
        <button class="btn" aria-label={`Arrêter : ${t.text}`} onclick={() => change({ stop: t.id })}>Arrêter</button>
      {:else}
        {#if t.rang}<b class="rang">Terminé</b>{:else}<span class="mut num">{left(t.seconds)}</span>{/if}
        <button class="btn" aria-label={`Relancer : ${t.text}`} onclick={() => change({ start: t.id })}>Lancer</button>
        <button class="mut link" aria-label={`Retirer : ${t.text}`} title="Retirer" onclick={() => change({ removeTimer: t.id })}>✕</button>
      {/if}
    </div>
  {:else}<p class="mut">Enclos, four, récolte : lance un minuteur, un son te prévient même pendant que tu joues.</p>{/each}
  {#if desk?.timers.some((t) => t.endsAt !== null)}<p class="mut">Masque cette fenêtre si elle te gêne, mais laisse le module activé : coupé, il ne sonne plus.</p>{/if}
  <form onsubmit={add}>
    <input class="name" aria-label="Nom" placeholder="Nom" maxlength="200" bind:value={text} />
    <input class="time" aria-label="Durée" placeholder="1h30" bind:value={duration} />
    <button class="btn">Lancer</button>
  </form>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
</Frame>

<style>
  form { display: flex; gap: 6px; margin-top: 8px; }
  .name { flex: 1; }
  .time { width: 64px; }
  .rang { color: var(--ac); }
</style>
