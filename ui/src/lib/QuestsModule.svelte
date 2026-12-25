<script lang="ts">
  import type { AppState } from '../api'
  import data from '../data/quetes.json'
  import { copy, toast } from './CopyName.svelte'
  import Frame from './Frame.svelte'
  import { guide, openSite, questPage, searchGuide } from './links'
  import { onTarget } from './live.svelte'
  import { copyChoice, elsewhere, fold, hopsOf, route, spot } from './world'

  let { state: app }: { state: AppState } = $props()
  type Goal = [string, number?, number?, string?]
  interface Quest { id: number; name: string; level: number; start: [string, number, number, string] | null; steps: [string, Goal[]][] }
  const quests: Quest[] = (data.quests as unknown as [number, string, number, Quest['start'] | 0, Quest['steps']][])
    .map(([id, name, level, start, steps]) => ({ id, name, level, start: start || null, steps }))
  const index = quests.map((q) => ({ q, name: fold(q.name), all: fold(`${q.name} ${q.start?.[0] ?? ''}`) }))
  let query = $state('')
  let picked = $state.raw<Quest | null>(null)
  let found = $derived.by(() => {
    const text = fold(query)
    const words = text.split(' ').filter(Boolean)
    if (!words.length) return []
    return index.filter((e) => words.every((w) => e.all.includes(w)))
      .sort((a, b) => Number(!a.name.startsWith(text)) - Number(!b.name.startsWith(text)) || a.q.level - b.q.level).slice(0, 40).map((e) => e.q)
  })
  function open(q: Quest) { picked = q; query = '' }
  onTarget((id) => { const q = quests.find((q) => String(q.id) === id); if (q) open(q) })
  function go(x: number, y: number, world = '') {
    const p = spot(x, y, world)
    const { space, mode } = copyChoice()
    void copy(route(p, space, hopsOf(mode)), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  }
</script>

{#snippet goal([text, x, y, world]: Goal)}
  {#if x !== undefined && y !== undefined}
    <button class="row result link" title="Copier le trajet" onclick={() => go(x, y, world)}><span class="grow text">{text}</span><span class="num pos">{x},{y}</span></button>
  {:else}<div class="row"><span class="grow text">{text}</span></div>{/if}
{/snippet}

<Frame title="Quêtes" state={app} pinned={app.settings.panels.quests.pinned}>
  <input type="search" aria-label="Chercher une quête ou un PNJ" placeholder="Quête ou PNJ de départ" autocomplete="off" bind:value={query}
    onkeydown={(e) => e.key === 'Enter' && found[0] && open(found[0])} />
  {#if query.trim()}
    {#each found as q (q.id)}<button class="row result link" onclick={() => open(q)}><span class="grow">{q.name}</span><span class="mut">niv. {q.level}</span></button>
    {:else}<p class="mut">Aucune quête trouvée</p>{/each}
  {:else if picked}
    <h2>{picked.name}</h2>
    <p class="mut">Niveau {picked.level}</p>
    <div class="buttons">{#if guide(picked.name)}<button class="btn" onclick={() => openSite(guide(picked!.name)!)}>Ouvrir le guide</button>{/if}
        <button class="btn" onclick={() => openSite(searchGuide(picked!.name))}>{guide(picked.name) ? 'Chercher' : 'Chercher un guide'}</button>
      <button class="btn" onclick={() => openSite(questPage(picked!.id))}>Fiche DofusDB</button></div>
    {#if picked.start}<h3>Départ</h3>{@render goal([picked.start[0] || 'Début de la quête', picked.start[1], picked.start[2], picked.start[3]])}{/if}
    {#each picked.steps as [name, goals], i (i)}<h3>{name}</h3>{#each goals as g, j (j)}{@render goal(g)}{/each}{/each}
    <p class="mut">Clique sur une ligne qui a une position pour copier son trajet. Toutes les étapes n'ont pas de position dans les fichiers du jeu.</p>
  {:else}<p class="mut">Cherche une quête : ses étapes, leurs positions en un clic, et son guide.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  h2 { margin: 8px 0 0; font-size: 18px; }
  p { margin: 4px 0; }
  .result { width: 100%; }
  .text { padding: 4px 0; }
  .pos { color: var(--ac); }
</style>
