<script lang="ts">
  import { backend, type AppState } from '../api'
  import CopyName, { copy, toast } from './CopyName.svelte'
  import { bossLoot, type Dungeon, dungeons, elements, entry, items, others, rate, type Monster, type Worth } from './dungeons'
  import Field from './Field.svelte'
  import { kamas, parseCount, percent, plural, signed } from './format'
  import Frame from './Frame.svelte'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'
  import { guide, openSite, searchGuide } from './links'
  import { changes, onTarget } from './live.svelte'
  import { clock, forget, hourly, note, pace } from './pace'
  import { lastSeen, remember } from './seen'
  import { command, elsewhere, fold, spot } from './world'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const tabs = { sheet: 'Donjons', worth: 'Rentabilité' }
  let tab = $state<keyof typeof tabs>('sheet')
  let query = $state('')
  let picked = $state.raw<Dungeon | null>(null)
  let worth = $state.raw<Worth>(new Map())
  let mine = $state({ prospecting: 100, ...read() })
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
  let recent = $state.raw(lastSeen<string>('donjons-vus'))
  let last = $derived(recent.flatMap((name) => dungeons.find((d) => d.name === name) ?? []))
  function open(d: Dungeon) { picked = d; query = ''; tab = 'sheet'; recent = remember('donjons-vus', d.name) }
  /** Rangés par niveau. Le 200 a sa ligne : c'est là qu'il y en a le plus. */
  const bands = ([[1, 50], [51, 100], [101, 150], [151, 199], [200, 200]] as const)
    .map(([low, high]) => ({ name: low === high ? `Niveau ${low}` : `Niveaux ${low} à ${high}`, list: dungeons.filter((d) => d.level >= low && d.level <= high) }))
  /** Reste déplié au retour d'une fiche. */
  let opened = $state<Record<string, boolean>>({})
  onTarget((name) => { const d = dungeons.find((d) => d.name === name); if (d) open(d) })
  function go(d: Dungeon) {
    const p = spot(...d.at!)
    void copy(command(p), elsewhere(p) && `, à utiliser une fois dans ${elsewhere(p)}`)
  }
  /** Éléments où la résistance est la plus basse. */
  const weak = (m: Monster) => Math.min(...m.percent)
</script>

{#snippet choice(d: Dungeon)}
  <button class="row go" onclick={() => open(d)}><span class="grow">{d.name}</span><span class="mut">niv. {d.level}</span></button>
{/snippet}
{#snippet fighter(m: Monster, boss: boolean)}
  <div class="fighter">
    <b>{m.name}</b> <span class="mut">niv. {m.level}, {kamas(m.life)} PV, {m.ap} PA, {m.mp} PM</span>
    <span class="res">{#each elements as e, i (e)}<span class={{ weak: m.percent[i] === weak(m) }} title={m.flat[i] ? `${m.flat[i]} de résistance fixe` : ''}>{`${e}\n${m.percent[i]}\u00a0%`}</span>{/each}</span>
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
    {#if query.trim()}
      <div class="list">
        {#each found.slice(0, 40) as d (d.name)}{@render choice(d)}
        {:else}<p class="empty"><b>Aucun donjon trouvé</b>Cherche aussi par le nom du boss.</p>{/each}
      </div>
    {:else if !picked}
      {#if last.length}<h3>Derniers vus</h3><div class="list">{#each last as d (d.name)}{@render choice(d)}{/each}</div><h3>Tous</h3>{/if}
      {#each bands as b (b.name)}
        <details bind:open={opened[b.name]}><summary>{b.name} <span class="mut">{b.list.length}</span></summary>{#each b.list as d (d.name)}{@render choice(d)}{/each}</details>
      {/each}
    {:else}
      <div class="head"><h2>{picked.name}</h2><button class="small-link" onclick={() => (picked = null)}>Tous</button></div>
      <p class="mut">Niveau conseillé {picked.level}, {plural(picked.rooms, 'salle')}</p>
      {#if picked.at}<button class="btn main" onclick={() => go(picked!)}><Icon name="copy" />Copier le trajet<b aria-hidden="true">{picked.at[0]},{picked.at[1]}</b></button>{/if}
      <div class="even">
        {#if guide(picked.name)}<button class="btn" onclick={() => openSite(guide(picked!.name)!)}>Ouvrir le guide</button>{/if}
        <button class="btn" onclick={() => openSite(searchGuide(picked!.name))}>{guide(picked.name) ? 'Chercher' : 'Chercher un guide'}</button>
      </div>
      <h3>Boss</h3>
      {#each picked.bosses as m (m.id)}{@render fighter(m, true)}{/each}
      {#each picked.notes as [name, text], i (i)}<details open={picked.notes.length === 1}><summary>Mécanique : {name}</summary><p class="rules">{text}</p></details>{/each}

      <h3>Entrée et butin{picked.bosses.some((b) => b.loot.length) ? `, à ${mine.prospecting} de prospection` : ''}</h3>
      {#each picked.keys as [id, n] (id)}
        <div class="line"><ItemPic id={others[id] ? undefined : id} /><span class="grow">{n > 1 ? `${n} × ` : ''}<CopyName name={items[id] ?? others[id] ?? `Objet ${id}`} /></span>
          <span class={['num', { mut: others[id] }]}>{others[id] ? 'prix non suivi' : worth.get(id)?.cost == null ? 'prix ?' : `−${kamas(worth.get(id)!.cost! * n)}`}</span></div>
      {/each}
      {#each picked.bosses.flatMap((b) => b.loot) as [id, base], i (i)}
        <div class="line"><ItemPic {id} /><span class="grow"><CopyName name={items[id] ?? `Objet ${id}`} /></span><span class="mut">{percent(rate(base, mine.prospecting))}</span>
          <span class="num">{worth.get(id)?.sale == null ? 'prix ?' : kamas(worth.get(id)!.sale!)}</span></div>
      {/each}
      {let took = $derived(lasts(picked.name))}
      <div class="line run"><span class="grow">{#if took}{clock(took.ms)} en moyenne,<br /><span class="mut">sur {took.tries} <button class="small-link" onclick={() => { forget(`donjon|${picked!.name}`); timed += 1 }}>effacer</button></span>{:else}<span class="mut">Pour voir le gain par heure</span>{/if}</span>
        <button class="btn" onclick={() => chrono(picked!)}>{run?.name === picked.name ? 'Run fini' : 'Chronométrer un run'}</button></div>
      {#if missed}<p class="mut">Durée non retenue : il faut entre 20 secondes et 2 heures.</p>{/if}
      {#if run && run.name !== picked.name}<p class="mut">Un run est en cours dans {run.name}.</p>{/if}

      {#if picked.others.length}<details><summary>Autres monstres <span class="mut">{picked.others.length}</span></summary>{#each picked.others as m (m.id)}{@render fighter(m, false)}{/each}</details>{/if}
      {#if picked.quests.length}<details><summary>Quêtes liées <span class="mut">{picked.quests.length}</span></summary>{#each picked.quests as [id, name] (id)}<button class="row go" onclick={() => backend.invoke('open_on', { id: 'quests', target: String(id) })}><span class="grow">{name}</span></button>{/each}</details>{/if}
      {#if picked.wins.length}<details><summary>Succès <span class="mut">{picked.wins.length}</span></summary>{#each picked.wins as [name, goal], i (i)}<div class="row"><span class="grow text">{name}<br /><span class="mut">{goal}</span></span></div>{/each}</details>{/if}
    {/if}
  {:else}
    <div class="row"><span class="grow">Ta prospection</span><Field label="Ta prospection" value={String(mine.prospecting)} commit={(t) => set('prospecting', t, 2000)} /></div>
    <div class="list">
      {#each ranking as r (r.d.name)}
        {let took = $derived(lasts(r.d.name))}
        <button class="row go" aria-label={r.d.name} onclick={() => open(r.d)}><span class="grow text">{r.d.name}<br />
            <span class="mut">niv. {r.d.level}, entrée {kamas(r.key!)}{r.d.keys.some(([id]) => others[id]) ? ' plus un objet au prix non suivi' : ''}{r.loot.unknown ? `, ${plural(r.loot.unknown, 'objet')} sans prix` : ''}</span></span>
          <span class="num right"><b class={{ gain: r.gain > 0 }}>{signed(r.gain)}</b>{#if took}<br /><span class="mut">{signed(hourly(r.gain, took.ms))} par heure</span>{/if}</span></button>
      {:else}<p class="empty"><b>Pas encore assez de prix</b>Ouvre l'HDV sur les butins de boss et les clés : leurs prix se relèvent tout seuls.</p>{/each}
    </div>
    {#if ranking.length}<p class="mut">Butin moyen des boss, moins les clés, pour {plural(team, 'personnage')}. Les autres monstres s'ajoutent en plus. Chronomètre un run dans une fiche pour voir le gain par heure.</p>{/if}
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  p { margin: 4px 0; }
  .head { margin-top: 10px; }
  .btn.main { margin-top: 8px; }
  .text { padding: 4px 0; line-height: 1.3; }
  .fighter { display: block; padding: 2px 0 8px; line-height: 1.35; }
  .fighter > b { font-weight: 600; font-size: 15px; }
  .res { display: grid; grid-template-columns: repeat(5, 1fr); gap: 2px; margin: 5px 0 3px; }
  .res > span { padding: 4px 0 5px; text-align: center; white-space: pre-line; font-size: 13px; line-height: 1.25; background: var(--field); }
  .res > .weak { background: var(--h); color: var(--hink); font-weight: 600; }
  .line { display: flex; align-items: center; gap: 10px; min-height: 30px; }
  .run { margin: 6px 0; line-height: 1.3; }
  .gain { color: var(--ac); }
  .right { text-align: right; line-height: 1.3; }
  .right b { font-size: 16px; font-weight: 600; }
  .rules { white-space: pre-line; font-size: 13px; }
</style>
