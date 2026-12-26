<script lang="ts" module>
  import { SvelteMap, SvelteSet } from 'svelte/reactivity'
  import { backend } from '../api'

  /** Numéros d'image demandés au moteur, pour les listes qui n'ont que le numéro de l'objet. */
  const icons = new SvelteMap<number, number>()
  const asked = new Set<number>()
  let waiting: number[] = []
  /** Images introuvables ou hors ligne : le dessin reste, sans nouvel essai à chaque affichage. */
  const broken = new SvelteSet<number>()
  window.addEventListener('online', () => broken.clear())
  /** Autant que le moteur en rend d'un coup. */
  const MOST = 80

  /** Une seule demande pour toute une liste. */
  function ask(id: number) {
    if (asked.has(id)) return
    asked.add(id)
    if (waiting.push(id) === 1) queueMicrotask(send)
  }
  function send() {
    const all = waiting
    waiting = []
    for (let i = 0; i < all.length; i += MOST) {
      const items = all.slice(i, i + MOST)
      void backend.invoke<{ id: number; icon: number }[]>('search_details', { items })
        .then((l) => l?.forEach((d) => icons.set(d.id, d.icon)), () => items.forEach((id) => asked.delete(id)))
    }
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'

  /** Image d'un objet, dans une place fixe. `icon` : numéro d'image s'il est connu, sinon `id` suffit. */
  let { icon, id, size = 24, fallback = 'stock' }: { icon?: number | null; id?: number; size?: number; fallback?: IconName } = $props()
  $effect(() => { if (icon === undefined && id !== undefined) ask(id) })
  let shown = $derived(icon ?? (id === undefined ? undefined : icons.get(id)))
</script>

<span class="pic" style:width={`${size}px`} style:height={`${size}px`}>
  {#if shown && !broken.has(shown)}<img src={`https://api.dofusdu.de/dofus3/v1/img/item/${shown}-64.png`} alt="" width={size} height={size} loading="lazy" decoding="async" referrerpolicy="no-referrer" onerror={() => broken.add(shown)} />
  {:else}<Icon name={fallback} />{/if}
</span>

<style>
  .pic { flex: none; display: inline-grid; place-items: center; vertical-align: middle; color: var(--mut); }
  img { display: block; object-fit: contain; }
  .pic :global(.ic) { width: 66%; height: 66%; opacity: .7; }
</style>
