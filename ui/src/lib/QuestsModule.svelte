<script lang="ts">
  import type { AppState } from '../api'
  import data from '../data/quetes.json'
  import { copy, toast } from './CopyName.svelte'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import { guide, openSite, questPage, searchGuide } from './links'
  import { onTarget } from './live.svelte'
  import { lastSeen, remember } from './seen'
  import { command, elsewhere, fold, spot } from './world'

  let { state: app }: { state: AppState } = $props()
  type Goal = [string, number?, number?, string?]
  interface Quest { id: number; name: string; level: number; start: [string, number, number, string] | null; steps: [string, Goal[]][] }
  const quests: Quest[] = (data.quests as unknown as [number, string, number, Quest['start'] | 0, Quest['steps']][])
    .map(([id, name, level, start, steps]) => ({ id, name, level, start: start || null, steps }))
  const index = quests.map((q) => ({ q, name: fold(q.name), all: fold(`${q.name} ${q.start?.[0] ?? ''}`) }))
  let query = $state('')
  let recent = $state.raw(lastSeen<number>('quetes-vues'))
  let last = $derived(recent.flatMap((id) => quests.find((q) => q.id === id) ?? []))
  /** La dernière ouverte revient avec la fenêtre : une quête se fait en plusieurs fois. */
  // svelte-ignore state_referenced_locally
  let picked = $state.raw<Quest | null>(last[0] ?? null)
  let found = $derived.by(() => {
    const text = fold(query)
    const words = text.split(' ').filter(Boolean)
    if (!words.length) return []
    return index.filter((e) => words.every((w) => e.all.includes(w)))
      .sort((a, b) => Number(!a.name.startsWith(text)) - Number(!b.name.startsWith(text)) || a.q.level - b.q.level).slice(0, 40).map((e) => e.q)
  })
  function open(q: Quest) { picked = q; query = ''; recent = remember('quetes-vues', q.id) }
  onTarget((id) => { const q = quests.find((q) => String(q.id) === id); if (q) open(q) })
  function go(x: number, y: number, world = '') {
    const p = spot(x, y, world)
    void copy(command(p), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  }
</script>

{#snippet choice(q: Quest)}
  <button class="row go" onclick={() => open(q)}><span class="grow">{q.name}</span><span class="mut">niv. {q.level}</span></button>
{/snippet}
{#snippet goal([text, x, y, world]: Goal)}
  {#if x !== undefined && y !== undefined}
    <button class="row go" title="Copier le trajet" onclick={() => go(x, y, world)}><span class="grow text">{text}</span><b class="num pos">{x},{y}</b></button>
  {:else}<div class="row"><span class="grow text">{text}</span></div>{/if}
{/snippet}

<Frame title="Quêtes" state={app} pinned={app.settings.panels.quests.pinned}>
  <input type="search" aria-label="Chercher une quête ou un PNJ" placeholder="Quête ou PNJ de départ" autocomplete="off" bind:value={query}
    onkeydown={(e) => e.key === 'Enter' && found[0] && open(found[0])} />
  {#if query.trim()}
    <div class="list">
      {#each found as q (q.id)}{@render choice(q)}
      {:else}<p class="empty"><b>Aucune quête trouvée</b>Essaie un seul mot de son nom, ou le PNJ qui la donne.</p>{/each}
    </div>
  {:else if picked}
    {let start = $derived(picked.start)}
    <div class="head"><h2>{picked.name}</h2><button class="small-link" onclick={() => (picked = null)}>Dernières</button></div>
    <p class="mut">Niveau {picked.level}{start?.[0] ? `, départ : ${start[0]}` : ''}</p>
    {#if start}<button class="btn main" onclick={() => go(start[1], start[2], start[3])}><Icon name="copy" />Copier le départ<b aria-hidden="true">{start[1]},{start[2]}</b></button>{/if}
    <div class="even">{#if guide(picked.name)}<button class="btn" onclick={() => openSite(guide(picked!.name)!)}>Ouvrir le guide</button>{/if}
      <button class="btn" onclick={() => openSite(searchGuide(picked!.name))}>{guide(picked.name) ? 'Chercher' : 'Chercher un guide'}</button>
      <button class="btn" onclick={() => openSite(questPage(picked!.id))}>Fiche DofusDB</button></div>
    {#each picked.steps as [name, goals], i (i)}{#if picked.steps.length > 1 || name !== picked.name}<h3>{name}</h3>{/if}<div class="list">{#each goals as g, j (j)}{@render goal(g)}{/each}</div>{/each}
    <p class="mut">Clique sur une position pour copier son trajet. Toutes les étapes n'en ont pas dans les fichiers du jeu.</p>
  {:else if last.length}
    <h3>Dernières vues</h3>
    <div class="list">{#each last as q (q.id)}{@render choice(q)}{/each}</div>
  {:else}<p class="empty"><b>Cherche une quête</b>Tu auras son départ à copier, ses étapes avec leurs positions, et son guide.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .head { margin-top: 10px; }
  p { margin: 4px 0; }
  .btn.main { margin: 8px 0 2px; }
  .even .btn { padding: 7px 2px; font-size: 13px; }
  .text { padding: 5px 0; line-height: 1.3; }
  .pos { color: var(--ac); font-weight: 600; }
</style>
