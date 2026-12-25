<script lang="ts">
  import { onDestroy } from 'svelte'
  import { backend, type AppState } from '../api'
  import { day, isDone, type Desk, type Task } from './desk'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let desk = $state.raw<Desk | null>(null)
  let notes = $state('')
  let text = $state('')
  let repeat = $state<Task['repeat']>('never')
  let error = $state('')
  let timer: ReturnType<typeof setTimeout> | undefined

  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => {
      if (!d) return
      // Une saisie en cours n'est pas remplacée par la version enregistrée.
      if (!timer) notes = d.notes
      desk = d
    })
  })
  async function change(change: unknown) {
    error = ''
    try { await backend.invoke('desk_change', { change }) } catch (e) { error = String(e) }
    live.bump()
  }
  function flush() {
    if (!timer) return
    clearTimeout(timer)
    timer = undefined
    void change({ notes })
  }
  function typed() {
    clearTimeout(timer)
    timer = setTimeout(flush, 600)
  }
  onDestroy(flush)
  function add(e: SubmitEvent) {
    e.preventDefault()
    if (!text.trim()) return
    void change({ addTask: { text: text.trim(), repeat } })
    text = ''
  }
  const names = { never: 'une fois', daily: 'chaque jour', weekly: 'chaque semaine' }
</script>

<Frame title="Pense-bête" state={app} pinned={app.settings.panels.notes.pinned}>
  {#if desk}
    {#each desk.tasks as t (t.id)}
      {let done = $derived((live.count, isDone(t)))}
      <div class="row">
        <label class={['grow', 'task', { done }]}>
          <input type="checkbox" checked={done} aria-label={t.text} onchange={() => change({ done: { id: t.id, day: done ? null : day(new Date()) } })} />
          <span>{t.text}</span></label>
        {#if t.repeat !== 'never'}<span class="mut">{names[t.repeat]}</span>{/if}
        <button class="mut link" aria-label={`Retirer : ${t.text}`} title="Retirer" onclick={() => change({ removeTask: t.id })}>✕</button>
      </div>
    {/each}
    <form onsubmit={add}>
      <input class="grow" aria-label="Nouvelle tâche" placeholder="Nouvelle tâche" maxlength="200" bind:value={text} />
      <select aria-label="Répéter" bind:value={repeat}>
        {#each Object.entries(names) as [id, name] (id)}<option value={id}>{name}</option>{/each}
      </select>
      <button class="btn">Ajouter</button>
    </form>
    <textarea aria-label="Notes" placeholder="Notes" rows="8" bind:value={notes} oninput={typed} onblur={flush}></textarea>
  {/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
</Frame>

<style>
  .task { display: flex; align-items: center; gap: 8px; cursor: pointer; }
  .done span { text-decoration: line-through; color: var(--mut); }
  form { display: flex; flex-wrap: wrap; gap: 6px; margin: 8px 0; }
  form input { flex: 1 1 150px; }
  textarea { width: 100%; resize: none; user-select: text; font: inherit; color: inherit; background: var(--field); border: 1px solid var(--edge); border-radius: 4px; padding: 8px; }
</style>
