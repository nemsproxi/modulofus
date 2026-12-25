<script lang="ts">
  import { backend, type AppState } from '../api'
  import BattleGrid from './BattleGrid.svelte'
  import { removed } from './combat'
  import CopyName, { copy, toast } from './CopyName.svelte'
  import { bossLoot, type Dungeon, dungeons, elements, entry, items, others, rate, type Monster, type Worth } from './dungeons'
  import Field from './Field.svelte'
  import { kamas, parseCount, percent, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import { guide, openSite, searchGuide } from './links'
  import { changes, onTarget } from './live.svelte'
  import { clock, forget, hourly, note, pace } from './pace'
  import { copyChoice, elsewhere, fold, hopsOf, route, spot } from './world'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const tabs = { sheet: 'Donjons', worth: 'Rentabilité', removal: 'Retrait PA/PM', grid: 'Grille' }
  let tab = $state<keyof typeof tabs>('sheet')
  let query = $state('')
  let picked = $state.raw<Dungeon | null>(null)
  let worth = $state.raw<Worth>(new Map())
  let mine = $state({ prospecting: 100, removal: 100, tries: 2, ...read() })
  let team = $derived(Math.max(1, app.accounts.length))

  function read(): object { try { return JSON.parse(localStorage.getItem('dungeons') ?? '{}') } catch { return {} } }
  function set(name: keyof typeof mine, text: string, max: number) {
    const n = parseCount(text, 1, max)
    if (n === null) return false
    mine[name] = n
    try { localStorage.setItem('dungeons', JSON.stringify(mine)) } catch { /* perdu à la fermeture, sans gravité */ }
  }
  $effect(() => {
    void live.count
    void backend.invoke<[number, number | null, number | null][]>('craft_worth', { items: Object.keys(items).map(Number) })
      .then((l) => (worth = new Map((l ?? []).map(([id, sale, cost]) => [id, { sale, cost }]))))
  })
  const index = dungeons.map((d) => ({ d, text: fold([d.name, ...d.bosses.map((b) => b.name)].join(' ')) }))
  let found = $derived.by(() => {
    const words = fold(query).split(' ').filter(Boolean)
    return index.filter((e) => words.every((w) => e.text.includes(w))).map((e) => e.d)
  })
  let ranking = $derived(dungeons.map((d) => ({ d, loot: bossLoot(d, worth, mine.prospecting), key: entry(d, worth) }))
    .filter((r) => r.loot.value > 0 && r.key !== null)
    .map((r) => ({ ...r, gain: (r.loot.value - r.key!) * team }))
    .sort((a, b) => b.gain - a.gain).slice(0, 40))
  /** Run en cours : donjon et départ. */
  let run = $state.raw<{ name: string; at: number } | null>(null)
  let timed = $state(0)
  const lasts = (name: string) => (timed >= 0 ? pace(`donjon|${name}`) : null)
  let missed = $state(false)
  function chrono(d: Dungeon) {
    missed = false
    if (run?.name === d.name) { missed = !note(`donjon|${d.name}`, Date.now() - run.at); run = null; timed += 1 }
    else run = { name: d.name, at: Date.now() }
  }
  function open(d: Dungeon) { picked = d; query = ''; tab = 'sheet' }
  onTarget((name) => { const d = dungeons.find((d) => d.name === name); if (d) open(d) })
  function go(d: Dungeon) {
    const p = spot(...d.at!)
    const { space, mode } = copyChoice()
    void copy(route(p, space, hopsOf(mode)), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  }
  /** Éléments où la résistance est la plus basse. */
  const weak = (m: Monster) => Math.min(...m.percent)
</script>

{#snippet fighter(m: Monster, boss: boolean)}
  <div class="fighter">
    <b>{m.name}</b><span class="mut">niv. {m.level}, {kamas(m.life)} PV, {m.ap} PA, {m.mp} PM</span>
    <span class="res">{#each elements as e, i (e)}<span class={{ weak: m.percent[i] === weak(m) }} title={m.flat[i] ? `${m.flat[i]} de résistance fixe` : ''}>{e} {m.percent[i]} %</span>{/each}</span>
    {#if boss}<span class="mut">Esquive : {m.dodgeAp} PA, {m.dodgeMp} PM</span>{/if}
  </div>
{/snippet}

<Frame title="Donjons" state={app} pinned={app.settings.panels.dungeons.pinned}>
  <div role="tablist" class="tabs">
    {#each Object.entries(tabs) as [id, name] (id)}
      <button role="tab" aria-selected={tab === id} onclick={() => (tab = id as keyof typeof tabs)}>{name}</button>
    {/each}
  </div>

  {#if tab === 'sheet'}
    <input type="search" aria-label="Chercher un donjon ou un boss" placeholder="Donjon ou boss" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found[0] && open(found[0])} />
    {#if query.trim() || !picked}
      {#each found.slice(0, query.trim() ? 40 : 200) as d (d.name)}
        <button class="row result link" onclick={() => open(d)}><span class="grow">{d.name}</span><span class="mut">niv. {d.level}</span></button>
      {:else}<p class="mut">Aucun donjon trouvé</p>{/each}
    {:else}
      <div class="head"><h2>{picked.name}</h2><button class="small-link" onclick={() => (picked = null)}>Tous</button></div>
      <p class="mut">Niveau conseillé {picked.level}, {plural(picked.rooms, 'salle')}</p>
      <div class="buttons">
        {#if picked.at}<button class="btn" onclick={() => go(picked!)}>Copier le trajet</button>{/if}
        {#if guide(picked.name)}<button class="btn" onclick={() => openSite(guide(picked!.name)!)}>Ouvrir le guide</button>{/if}
        <button class="btn" onclick={() => openSite(searchGuide(picked!.name))}>{guide(picked.name) ? 'Chercher' : 'Chercher un guide'}</button>
        <button class="btn" onclick={() => chrono(picked!)}>{run?.name === picked.name ? 'Run fini' : 'Chronométrer un run'}</button>
      </div>
      {#if missed}<p class="mut">Durée non retenue : il faut entre 20 secondes et 2 heures.</p>{/if}
      {#if run && run.name !== picked.name}<p class="mut">Un run est en cours dans {run.name}.</p>{/if}
      {let took = $derived(lasts(picked.name))}
      {#if took}<p class="mut">{clock(took.ms)} en moyenne, sur {took.tries} <button class="small-link" onclick={() => { forget(`donjon|${picked!.name}`); timed += 1 }}>effacer</button></p>{/if}
      {#each picked.keys as [id, n] (id)}
        <div class="row"><span class="grow">{n > 1 ? `${n} × ` : ''}<CopyName name={items[id] ?? others[id] ?? `Objet ${id}`} /></span>
          <span class={['num', { mut: others[id] }]}>{others[id] ? 'prix non suivi' : worth.get(id)?.cost == null ? 'prix ?' : kamas(worth.get(id)!.cost! * n)}</span></div>
      {/each}
      <h3>Boss</h3>
      {#each picked.bosses as m (m.id)}{@render fighter(m, true)}{/each}
      {#each picked.notes as [name, text], i (i)}<details open={picked.notes.length === 1}><summary>Mécanique : {name}</summary><p class="rules">{text}</p></details>{/each}
      {#if picked.bosses.some((b) => b.loot.length)}
        <h3>Butin, à {mine.prospecting} de prospection</h3>
        {#each picked.bosses.flatMap((b) => b.loot) as [id, base], i (i)}
          <div class="row"><span class="grow"><CopyName name={items[id] ?? `Objet ${id}`} /></span><span class="mut">{percent(rate(base, mine.prospecting))}</span>
            <span class="num">{worth.get(id)?.sale == null ? 'prix ?' : kamas(worth.get(id)!.sale!)}</span></div>
        {/each}
      {/if}
      {#if picked.others.length}<h3>Autres monstres</h3>{#each picked.others as m (m.id)}{@render fighter(m, false)}{/each}{/if}
      {#if picked.quests.length}<h3>Quêtes liées</h3>{#each picked.quests as [id, name] (id)}<button class="row result link" onclick={() => backend.invoke('open_on', { id: 'quests', target: String(id) })}><span class="grow">{name}</span></button>{/each}{/if}
      {#if picked.wins.length}<h3>Succès</h3>{#each picked.wins as [name, goal], i (i)}<div class="row"><span class="grow text">{name}<br /><span class="mut">{goal}</span></span></div>{/each}{/if}
    {/if}
  {:else if tab === 'worth'}
    <div class="row"><span class="grow">Ta prospection</span><Field label="Ta prospection" value={String(mine.prospecting)} commit={(t) => set('prospecting', t, 2000)} /></div>
    {#each ranking as r (r.d.name)}
      <div class="row"><span class="grow text"><button class="link" onclick={() => open(r.d)}>{r.d.name}</button><br />
          <span class="mut">niv. {r.d.level}, entrée {kamas(r.key!)}{r.d.keys.some(([id]) => others[id]) ? ' plus un objet au prix non suivi' : ''}{r.loot.unknown ? `, ${plural(r.loot.unknown, 'objet')} sans prix` : ''}</span></span>
        {let took = $derived(lasts(r.d.name))}
        <span class={['num right', { gain: r.gain > 0 }]}>{signed(r.gain)}{#if took}<br /><span class="mut">{signed(hourly(r.gain, took.ms))} par heure</span>{/if}</span></div>
    {:else}<p class="mut">Il manque les prix des butins de boss et des clés. Ils se relèvent quand tu ouvres l'HDV.</p>{/each}
    {#if ranking.length}<p class="mut">Butin moyen des boss, moins les clés, pour {plural(team, 'personnage')}. Les autres monstres s'ajoutent en plus. Chronomètre un run dans une fiche pour voir le gain par heure.</p>{/if}
  {:else if tab === 'grid'}<BattleGrid />
  {:else}
    <div class="row"><span class="grow">Ton retrait</span><Field label="Ton retrait" value={String(mine.removal)} commit={(t) => set('removal', t, 2000)} /></div>
    <div class="row"><span class="grow">Points visés par le sort</span><Field label="Points visés par le sort" value={String(mine.tries)} commit={(t) => set('tries', t, 12)} /></div>
    {#if picked}
      <h3>{picked.name}</h3>
      {#each [...picked.bosses, ...picked.others] as m (m.id)}
        {let ap = $derived(removed(mine.removal, m.dodgeAp, m.ap, mine.tries))}
        {let mp = $derived(removed(mine.removal, m.dodgeMp, m.mp, mine.tries))}
        <div class="row"><span class="grow text">{m.name}<br /><span class="mut">Esquive {m.dodgeAp} PA, {m.dodgeMp} PM</span></span>
          <span class="num right">−{ap.mean.toFixed(1).replace('.', ',')} PA<br /><span class="mut">{percent(ap.any * 100)} d'en retirer</span></span>
          <span class="num right">−{mp.mean.toFixed(1).replace('.', ',')} PM<br /><span class="mut">{percent(mp.any * 100)}</span></span></div>
      {/each}
      <p class="mut">Moyenne quand la cible a tous ses points. Formule des joueurs, entre 10 et 90 % par point.</p>
    {:else}<p class="mut">Choisis d'abord un donjon dans le premier onglet.</p>{/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  .head { display: flex; align-items: baseline; gap: 10px; }
  h2 { flex: 1; margin: 8px 0 0; font-size: 18px; }
  p { margin: 4px 0; }
  .result { width: 100%; }
  .text { padding: 4px 0; }
  .fighter { display: grid; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .res { display: flex; flex-wrap: wrap; gap: 2px 10px; font-size: 13px; }
  .weak { color: var(--ac); font-weight: 650; }
  .gain { color: var(--ac); }
  .right { text-align: right; }
  .rules { white-space: pre-line; font-size: 13px; }
  summary { cursor: pointer; padding: 6px 0; }
</style>
