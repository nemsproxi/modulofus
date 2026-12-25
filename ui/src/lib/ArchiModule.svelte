<script lang="ts">
  import { backend, type AppState } from '../api'
  import data from '../data/archimonstres.json'
  import CopyName, { toast } from './CopyName.svelte'
  import type { Desk } from './desk'
  import Frame from './Frame.svelte'
  import { changes, onTarget } from './live.svelte'
  import { fold } from './world'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const all = (data.monsters as [number, string, string, number, number, string[]][]).map(([id, name, base, low, high, zones]) => ({
    id, name, base, low, high, zones, text: fold([name, base, ...zones].join(' ')),
  }))
  let captures = $state.raw<Record<string, number[]>>({})
  let picked = $state('')
  let query = $state('')
  let missing = $state(false)
  onTarget((name) => (query = name))

  $effect(() => {
    void live.count
    void backend.invoke<Desk>('desk_get').then((d) => { captures = d?.captures ?? {}; loaded = true })
  })
  let names = $derived([...new Set([...(picked ? [picked] : []), ...app.accounts.flatMap((a) => a.name ?? []), ...Object.keys(captures)])])
  let character = $derived(picked || (names[0] ?? ''))
  // Retenu dès l'affichage : fermer ou réordonner les comptes ne doit pas changer la liste qu'on coche.
  $effect(() => { if (loaded && !picked && names[0]) picked = names[0] })
  let loaded = $state(false)
  let erasing = $state(false)
  async function forget() {
    await backend.invoke('desk_change', { change: { forgetCaptures: character } })
    picked = ''
    erasing = false
    live.bump()
  }
  let owned = $derived(new Set(captures[character] ?? []))
  let shown = $derived.by(() => {
    const words = fold(query).split(' ')
    return all.filter((m) => (!missing || !owned.has(m.id)) && words.every((w) => m.text.includes(w)))
  })
  async function toggle(monster: number, on: boolean) {
    await backend.invoke('desk_change', { change: { capture: { character, monster, on } } })
    live.bump()
  }
</script>

<Frame title="Archimonstres" state={app} pinned={app.settings.panels.archi.pinned}>
  {#if character}
    <div class="row"><select class="grow" aria-label="Personnage" value={character} onchange={(e) => { picked = e.currentTarget.value; erasing = false }}>
        {#each names as n (n)}<option value={n}>{n}</option>{/each}
      </select><b class="num">{owned.size} / {all.length}</b></div>
    <input type="search" aria-label="Chercher un monstre ou une zone" placeholder="Monstre ou zone" autocomplete="off" bind:value={query} />
    <label class="row"><span class="grow">Seulement ceux qui manquent</span><input type="checkbox" bind:checked={missing} aria-label="Seulement ceux qui manquent" /></label>
    <ul>
      {#each shown as m (m.id)}
        <li class="row"><input type="checkbox" aria-label={m.name} checked={owned.has(m.id)} onchange={(e) => toggle(m.id, e.currentTarget.checked)} />
          <span class="grow text"><CopyName name={m.name} /><br />
            <span class="mut">{m.base}, niv. {m.low === m.high ? m.low : `${m.low} à ${m.high}`}<br />{m.zones.join(', ')}</span></span></li>
      {:else}<li class="mut">Rien trouvé</li>{/each}
    </ul>
    {#if owned.size}
      {#if erasing}<div class="row"><span class="grow warn">Effacer les {owned.size} captures de {character} ?</span>
          <button class="btn" onclick={forget}>Oui, effacer</button><button class="btn" onclick={() => (erasing = false)}>Non</button></div>
      {:else}<button class="btn" onclick={() => (erasing = true)}>Effacer les captures de {character}</button>{/if}
    {/if}
  {:else}<p class="mut">Connecte un personnage dans Dofus : ses captures seront suivies ici, chacun à part.</p>{/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  input[type='search'] { margin-top: 6px; }
  .text { padding: 5px 0; }
</style>
