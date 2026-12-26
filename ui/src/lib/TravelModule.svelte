<script lang="ts">
  import { backend, type AppState } from '../api'
  import { copy, toast } from './CopyName.svelte'
  import type { Desk } from './desk'
  import { kamas, plural } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import { changes } from './live.svelte'
  import { byKey, elsewhere, fold, key, kinds, MINE, nearestZaap, parsePosition, search, spaced, travel, type Place } from './world'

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
  let space = $state(spaced())

  function keep(name: string, value: string) {
    try { localStorage.setItem(name, value) } catch { /* préférence perdue à la fermeture, sans gravité */ }
  }
  function setSpace(on: boolean) { space = on; keep('travel-space', on ? '1' : '0') }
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
  let whole = $state(false)
  // Une autre recherche repart d'une liste courte.
  $effect(() => { void [query, kind]; whole = false })
  const go = (p: Place) => copy(travel(p, space), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  /** Où c'est, et le zaap le plus proche, sans répéter le nom de la zone. */
  function where(p: Place) {
    const near = p.kind === 'Zaap' ? null : nearestZaap(p)
    const zaap = near && near.distance > 0 && `zaap ${near.zaap.name === p.zone ? '' : `${near.zaap.name} `}à ${plural(near.distance, 'carte')}`
    return [p.zone !== p.name && p.zone ? p.zone : p.kind !== MINE && p.kind, zaap].filter(Boolean).join(', ')
  }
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
  async function remove(p: Place) {
    try { await backend.invoke('desk_change', { change: { removePlace: p.id } }) } catch (e) { error = String(e) }
    live.bump()
  }
  async function star(p: Place) {
    await backend.invoke('desk_change', { change: { favorite: { place: key(p), on: !favorites.includes(key(p)) } } })
    live.bump()
  }
</script>

<Frame title="Déplacements" state={app} pinned={app.settings.panels.travel.pinned}
  help="Un clic, ou Entrée, copie la commande /travel à coller dans le chat de Dofus. L'étoile garde un lieu ici. Tous les PNJ n'ont pas de position dans les fichiers du jeu.">
  <div class="top">
    <input type="search" aria-label="Chercher un PNJ, un zaap ou un lieu" placeholder="PNJ, zaap, lieu, zone" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && shown[0] && go(shown[0])} />
    <select aria-label="Type de lieu" bind:value={kind}>
      <option value="">Tout</option>
      <option value={MINE}>{MINE}</option>
      {#each kinds as k (k)}<option value={k}>{k}</option>{/each}
    </select>
  </div>
  {#if !query.trim() && !kind && !shown.length}<p class="empty"><b>Cherche où tu veux aller</b></p>{/if}
  <ul class="list">
    {#each whole ? shown : shown.slice(0, 8) as p (p.id ?? key(p))}
      {let starred = $derived(favorites.includes(key(p)))}
      <li class="row go">
        <button class="place" onclick={() => go(p)}>
          <span class="grow"><span class="cut">{p.name}{#if p.level}<span class="mut">, niv. {p.level}</span>{/if}</span>
            {#if elsewhere(p)}<span class="warn cut">À utiliser dans {elsewhere(p)}</span>{:else}<span class="mut cut" title={[p.kind, where(p)].filter(Boolean).join(', ')}>{where(p)}</span>{/if}</span>
          <b class="num pos">{p.x},{p.y}</b>
        </button>
        {#if p.id !== undefined}
          <button class="x" aria-label={`Supprimer : ${p.name}`} title="Supprimer" onclick={() => remove(p)}><Icon name="close" /></button>
        {:else}<button class="x star" aria-pressed={starred} aria-label={`${starred ? 'Retirer des favoris' : 'Ajouter aux favoris'} : ${p.name}`} title="Favori" onclick={() => star(p)}><Icon name="star" /></button>{/if}
      </li>
    {:else}{#if query.trim()}<li class="empty"><b>Rien trouvé</b></li>{/if}{/each}
  </ul>
  {#if shown.length > 8 && !whole}<button class="more" onclick={() => (whole = true)}>Voir plus</button>
  {:else if (query.trim() || kind) && all.length > LIMIT}<p class="mut">{LIMIT} sur {kamas(all.length)}</p>{/if}
  {#if adding}
    <form onsubmit={add}>
      <div class="fields">
        <label>Nom<input aria-label="Nom du lieu" placeholder="Mon enclos" maxlength="200" autocomplete="off" bind:value={name} /></label>
        <label>Position<input aria-label="Position" placeholder="-12,5" autocomplete="off" bind:value={position} /></label>
      </div>
      <div class="even"><button class="btn">Ajouter</button><button type="button" class="btn" onclick={() => { adding = false; error = '' }}>Annuler</button></div>
    </form>
  {/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if !adding}<button class="more" onclick={() => (adding = true)}>Ajouter un lieu</button>{/if}
  <details><summary class="mut">Commande refusée ?</summary>
    <label class="row"><span class="grow">Écrire « /travel -12 5 »</span>
      <input type="checkbox" aria-label="Espace au lieu de la virgule" checked={space} onchange={(e) => setSpace(e.currentTarget.checked)} /></label>
  </details>
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .top { display: flex; gap: 4px; margin-bottom: 6px; }
  .top input { flex: 1; }
  .top select { width: 96px; height: 34px; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { line-height: 1.3; }
  .place { flex: 1; display: flex; align-items: center; gap: 8px; min-height: 46px; padding: 4px 0; }
  .warn { padding: 0; }
  .pos { color: var(--ac); font-size: 16px; font-weight: 600; }
  .star[aria-pressed='true'] { color: var(--ac); }
  .star[aria-pressed='true'] :global(.ic) { fill: currentColor; }
  .star :global(.ic) { width: 16px; height: 16px; }
</style>
