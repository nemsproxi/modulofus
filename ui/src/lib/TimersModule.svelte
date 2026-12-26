<script lang="ts">
  import { onMount } from 'svelte'
  import { backend, type AppState } from '../api'
  import { left, parseDuration, type Desk } from './desk'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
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
    await start(seconds)
  }
  const quick: [string, number][] = [['10 min', 600], ['30 min', 1800], ['1 h', 3600], ['2 h', 7200]]
  async function start(seconds: number) {
    if (await change({ addTimer: { text: text.trim() || 'Minuteur', seconds } })) text = duration = ''
  }
</script>

<Frame title="Minuteurs" state={app} pinned={app.settings.panels.timers.pinned}>
  {#each desk?.timers ?? [] as t (t.id)}
    {let rest = $derived(t.endsAt === null ? null : t.endsAt - now)}
    <div class={['timer', { rang: t.rang && rest === null }]}>
      <span class="grow">{t.text}</span>
      {#if rest !== null}
        <b class="num">{left(rest)}</b>
        <span class="acts"><button aria-label={`Arrêter : ${t.text}`} title="Arrêter" onclick={() => change({ stop: t.id })}><Icon name="stop" /></button></span>
        <span class="bar" style:width={`${Math.min(100, Math.max(0, 100 - (100 * rest) / t.seconds))}%`}></span>
      {:else}
        {#if t.rang}<b>Terminé</b>{:else}<span class="mut num">{left(t.seconds)}</span>{/if}
        <span class="acts"><button aria-label={`Relancer : ${t.text}`} title="Relancer" onclick={() => change({ start: t.id })}><Icon name="play" /></button>
          <button aria-label={`Retirer : ${t.text}`} title="Retirer" onclick={() => change({ removeTimer: t.id })}><Icon name="close" /></button></span>
      {/if}
    </div>
  {:else}<p class="empty"><b>Aucun minuteur</b>Enclos, four, récolte : un son te prévient, même pendant que tu joues.</p>{/each}
  <form onsubmit={add}>
    <div class="fields">
      <label>Nom<input aria-label="Nom" placeholder="facultatif" maxlength="200" autocomplete="off" bind:value={text} /></label>
      <label>Durée<input aria-label="Durée" placeholder="1h30" autocomplete="off" bind:value={duration} /></label>
    </div>
    {#if duration.trim()}<button class="btn main">Lancer</button>
    {:else}<div class="even" role="group" aria-label="Lancer tout de suite">
      {#each quick as [name, seconds] (seconds)}<button type="button" class="btn" title="Lancer tout de suite" onclick={() => start(seconds)}>{name}</button>{/each}</div>{/if}
  </form>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if desk?.timers.some((t) => t.endsAt !== null)}<p class="mut">Tu peux masquer cette fenêtre, mais laisse le module activé : coupé, il ne sonne plus.</p>{/if}
</Frame>

<style>
  p { margin: 6px 0; }
  .timer { position: relative; display: flex; align-items: center; gap: 10px; min-height: 44px; margin-bottom: 2px; padding: 4px 6px 4px 12px; background: var(--field); line-height: 1.3; }
  .timer b { font-size: 18px; font-weight: 600; }
  .timer.rang { background: var(--h); color: var(--hink); }
  .rang b { font-size: 15px; }
  .rang .acts button { color: inherit; background: none; }
  .rang .acts button:hover { background: #0002; }
  .bar { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--h); transition: width 1s linear; }
  .fields { grid-template-columns: 1fr 96px; }
</style>
