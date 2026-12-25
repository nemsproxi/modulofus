<script lang="ts">
  import { backend, type AppState } from '../api'
  import { copy, toast } from './CopyName.svelte'
  import type { Desk } from './desk'
  import { kamas } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import { byKey, copyChoice, elsewhere, fold, hopsOf, key, kinds, MINE, modes, nearestZaap, parsePosition, route, search, type Place } from './world'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let query = $state('')
  let kind = $state('')
  let favorites = $state.raw<string[]>([])
  let mine = $state.raw<Place[]>([])
  let adding = $state(false)
  let name = $state('')
  let position = $state('')
  let error = $state('')
  let space = $state(copyChoice().space)
  let mode = $state(copyChoice().mode)

  function keep(name: string, value: string) {
    try { localStorage.setItem(name, value) } catch { /* préférence perdue à la fermeture, sans gravité */ }
  }
  function setSpace(on: boolean) { space = on; keep('travel-space', on ? '1' : '0') }
  function setMode(id: string) { mode = id; keep('travel-mode', id) }
  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => {
      favorites = d?.favorites ?? []
      mine = (d?.places ?? []).map((p) => ({ ...p, kind: MINE, zone: '', world: '', level: 0 }))
    })
  })
  const LIMIT = 200
  let own = $derived(mine.filter((p) => fold(query).split(' ').every((w) => fold(`${p.name} ${MINE}`).includes(w))))
  let all = $derived(kind === MINE ? own : [...(kind ? [] : own), ...search(query, kind, Infinity)])
  let found = $derived(all.slice(0, LIMIT))
  let shown = $derived(query.trim() || kind ? found : [...mine, ...favorites.flatMap((k) => byKey.get(k) ?? [])])
  const go = (p: Place) => copy(route(p, space, hopsOf(mode)), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  async function add(e: SubmitEvent) {
    e.preventDefault()
    const at = parsePosition(position)
    if (!name.trim()) { error = 'Donne un nom à ce lieu.'; return }
    if (!at) { error = 'Position illisible. Exemples : -12,5 ou /travel -12,5'; return }
    error = ''
    try {
      await backend.invoke('desk_change', { change: { addPlace: { name: name.trim(), x: at[0], y: at[1] } } })
      name = position = ''
      adding = false
    } catch (e) { error = String(e) }
    live.bump()
  }
  async function hunt() {
    error = ''
    try { await backend.invoke('hunt_open') } catch (e) { error = String(e) }
  }
  async function remove(p: Place) {
    try { await backend.invoke('desk_change', { change: { removePlace: p.id } }) } catch (e) { error = String(e) }
    live.bump()
  }
  async function star(p: Place) {
    await backend.invoke('desk_change', { change: { favorite: { place: key(p), on: !favorites.includes(key(p)) } } })
    live.bump()
  }
</script>

<Frame title="Déplacements" state={app} pinned={app.settings.panels.travel.pinned}>
  <div class="top">
    <input type="search" aria-label="Chercher un PNJ, un zaap ou un lieu" placeholder="PNJ, zaap, lieu, zone" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && shown[0] && go(shown[0])} />
    <select aria-label="Type de lieu" bind:value={kind}>
      <option value="">Tout</option>
      <option value={MINE}>{MINE}</option>
      {#each kinds as k (k)}<option value={k}>{k}</option>{/each}
    </select>
  </div>
  {#if !query.trim() && !kind}<p class="mut">{shown.length ? 'Tes lieux et tes favoris. Un clic copie la commande.' : 'Un clic, ou Entrée, copie la commande /travel à coller dans le chat de Dofus.'}</p>{/if}
  <ul>
    {#each shown as p (p.id ?? key(p))}
      {let near = $derived(p.kind === 'Zaap' ? null : nearestZaap(p))}
      {let starred = $derived(favorites.includes(key(p)))}
      <li class="row">
        <button class="grow link place" onclick={() => go(p)}>
          <span>{p.name}{#if p.level}<span class="mut">, niv. {p.level}</span>{/if}</span>
          <span class="mut">{[p.kind, p.zone !== p.name && p.zone, p.world].filter(Boolean).join(', ')}{#if near && near.distance > 0}<br />Zaap {near.zaap.name}, à {near.distance} case{near.distance > 1 ? 's' : ''}{/if}</span>
          {#if elsewhere(p)}<span class="warn">Commande à utiliser une fois dans {elsewhere(p)}</span>{/if}
        </button>
        <span class="num pos">{p.x},{p.y}</span>
        {#if p.id !== undefined}
          <button class="mut link star" aria-label={`Supprimer : ${p.name}`} title="Supprimer" onclick={() => remove(p)}>✕</button>
        {:else}<button class="star" aria-pressed={starred} aria-label={`${starred ? 'Retirer des favoris' : 'Ajouter aux favoris'} : ${p.name}`} title="Favori" onclick={() => star(p)}>
          <svg viewBox="0 0 24 24"><path d="M12 3l2.8 5.9 6.2.8-4.6 4.4 1.2 6.4-5.6-3.1-5.6 3.1 1.2-6.4L3 9.7l6.2-.8z" /></svg></button>{/if}
      </li>
    {:else}{#if query.trim()}<li class="mut">Rien trouvé. Tous les PNJ n'ont pas de position dans les fichiers du jeu.</li>{/if}{/each}
  </ul>
  {#if (query.trim() || kind) && all.length > LIMIT}<p class="mut">{LIMIT} premiers sur {kamas(all.length)}, précise ta recherche</p>{/if}
  {#if adding}
    <form onsubmit={add}>
      <input class="name" aria-label="Nom du lieu" placeholder="Nom, ex. Mon enclos" maxlength="200" autocomplete="off" bind:value={name} />
      <input class="at" aria-label="Position" placeholder="-12,5" autocomplete="off" bind:value={position} />
      <button class="btn">Ajouter</button><button type="button" class="btn" onclick={() => { adding = false; error = '' }}>Annuler</button>
    </form>
  {:else}<div class="buttons"><button class="btn" onclick={() => (adding = true)}>Ajouter un lieu</button><button class="btn" title="Ouvre l'outil de DofusDB dans une petite fenêtre" onclick={hunt}>Chasse au trésor</button></div>{/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  <label class="row"><span class="grow mut">Commande copiée</span>
    <select aria-label="Commande copiée" value={mode} onchange={(e) => setMode(e.currentTarget.value)}>
      {#each modes as m (m.id)}<option value={m.id}>{m.name}</option>{/each}</select></label>
  <label class="row"><span class="grow mut">Espace au lieu de la virgule</span>
    <input type="checkbox" aria-label="Espace au lieu de la virgule" checked={space} onchange={(e) => setSpace(e.currentTarget.checked)} /></label>
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .top { display: flex; gap: 6px; }
  .top input { flex: 1; }
  .top select { width: 112px; height: 34px; }
  ul { list-style: none; margin: 6px 0 0; padding: 0; }
  .place { display: grid; padding: 5px 0; }
  form { display: flex; flex-wrap: wrap; gap: 6px; margin: 8px 0; }
  .name { flex: 1 1 180px; }
  .at { width: 96px; }
  .place .warn { padding: 0; }
  .pos { color: var(--ac); }
  .star { width: 24px; height: 28px; display: grid; place-items: center; }
  .star svg { width: 16px; height: 16px; fill: none; stroke: var(--mut); stroke-width: 1.8; stroke-linejoin: round; }
  .star[aria-pressed='true'] svg { fill: var(--ac); stroke: var(--ac); }
</style>
