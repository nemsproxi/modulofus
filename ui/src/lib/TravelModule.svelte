<script lang="ts">
  import { backend, type AppState } from '../api'
  import { copy, toast } from './CopyName.svelte'
  import type { Desk } from './desk'
  import { kamas } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import { byKey, elsewhere, key, kinds, nearestZaap, search, travel, type Place } from './world'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  let query = $state('')
  let kind = $state('')
  let favorites = $state.raw<string[]>([])
  let space = $state(read())

  function read() { try { return localStorage.getItem('travel-space') === '1' } catch { return false } }
  function setSpace(on: boolean) {
    space = on
    try { localStorage.setItem('travel-space', on ? '1' : '0') } catch { /* préférence perdue à la fermeture, sans gravité */ }
  }
  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => (favorites = d?.favorites ?? []))
  })
  const LIMIT = 200
  let all = $derived(search(query, kind, Infinity))
  let found = $derived(all.slice(0, LIMIT))
  let shown = $derived(query.trim() || kind ? found : favorites.flatMap((k) => byKey.get(k) ?? []))
  const go = (p: Place) => copy(travel(p, space), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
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
      {#each kinds as k (k)}<option value={k}>{k}</option>{/each}
    </select>
  </div>
  {#if !query.trim() && !kind}<p class="mut">{shown.length ? 'Tes favoris. Un clic copie la commande.' : 'Un clic, ou Entrée, copie la commande /travel à coller dans le chat de Dofus.'}</p>{/if}
  <ul>
    {#each shown as p (key(p))}
      {let near = $derived(p.kind === 'Zaap' ? null : nearestZaap(p))}
      {let starred = $derived(favorites.includes(key(p)))}
      <li class="row">
        <button class="grow link place" onclick={() => go(p)}>
          <span>{p.name}{#if p.level}<span class="mut">, niv. {p.level}</span>{/if}</span>
          <span class="mut">{[p.kind, p.zone !== p.name && p.zone, p.world].filter(Boolean).join(', ')}{#if near && near.distance > 0}<br />Zaap {near.zaap.name}, à {near.distance} case{near.distance > 1 ? 's' : ''}{/if}</span>
          {#if elsewhere(p)}<span class="warn">Commande à utiliser une fois dans {elsewhere(p)}</span>{/if}
        </button>
        <span class="num pos">{p.x},{p.y}</span>
        <button class="star" aria-pressed={starred} aria-label={`${starred ? 'Retirer des favoris' : 'Ajouter aux favoris'} : ${p.name}`} title="Favori" onclick={() => star(p)}>
          <svg viewBox="0 0 24 24"><path d="M12 3l2.8 5.9 6.2.8-4.6 4.4 1.2 6.4-5.6-3.1-5.6 3.1 1.2-6.4L3 9.7l6.2-.8z" /></svg></button>
      </li>
    {:else}{#if query.trim()}<li class="mut">Rien trouvé. Tous les PNJ n'ont pas de position dans les fichiers du jeu.</li>{/if}{/each}
  </ul>
  {#if (query.trim() || kind) && all.length > LIMIT}<p class="mut">{LIMIT} premiers sur {kamas(all.length)}, précise ta recherche</p>{/if}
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
  .place .warn { padding: 0; }
  .pos { color: var(--ac); }
  .star { width: 24px; height: 28px; display: grid; place-items: center; }
  .star svg { width: 16px; height: 16px; fill: none; stroke: var(--mut); stroke-width: 1.8; stroke-linejoin: round; }
  .star[aria-pressed='true'] svg { fill: var(--ac); stroke: var(--ac); }
</style>
