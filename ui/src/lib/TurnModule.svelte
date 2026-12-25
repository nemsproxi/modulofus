<script lang="ts">
  import { type AppState, backend } from '../api'
  import { dungeons } from './dungeons'
  import Field from './Field.svelte'
  import { ago, kamas, parseCount, plural } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import { bestTurn, classes, damage, fromOutfit, type Outfit, spells, type Stats } from './turn'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  type Saved = { account?: string; boss?: number; distance?: number; breeds: Record<string, number>; levels: Record<string, number>; own: Record<string, Partial<Record<Key, number>>> }
  type Key = 'strength' | 'intelligence' | 'chance' | 'agility' | 'power' | 'damage' | 'crit' | 'ap'
  const names: [Key, string][] = [['strength', 'Force'], ['intelligence', 'Intelligence'], ['chance', 'Chance'], ['agility', 'Agilité'], ['power', 'Puissance'], ['damage', 'Dommages'], ['crit', 'Critique (%)'], ['ap', 'PA']]
  const bosses = [...new Map(dungeons.flatMap((d) => d.bosses).map((b) => [b.id, b])).values()].sort((a, b) => a.name.localeCompare(b.name))
  let saved = $state<Saved>(read())
  let outfits = $state.raw<Outfit[]>([])
  function read(): Saved { try { return { breeds: {}, levels: {}, own: {}, ...JSON.parse(localStorage.getItem('turn') ?? '{}') } } catch { return { breeds: {}, levels: {}, own: {} } } }
  function save() { try { localStorage.setItem('turn', JSON.stringify(saved)) } catch { /* sans gravité */ } }
  $effect(() => {
    void live.count
    void backend.invoke<Outfit[]>('outfits').then((l) => (outfits = l ?? []))
  })
  // Sans tenue reçue, les comptes ouverts restent utilisables à la main.
  let people = $derived([...new Set([...outfits.map((o) => o.account), ...app.accounts.map((a) => a.name)])].filter(Boolean))
  let account = $derived(saved.account && people.includes(saved.account) ? saved.account : (people[0] ?? 'Moi'))
  let outfit = $derived(outfits.find((o) => o.account === account))
  let level = $derived(saved.levels[account] ?? outfit?.level ?? 200)
  let auto = $derived(fromOutfit({ account, items: outfit?.items ?? [], effects: outfit?.effects ?? {}, level }))
  let own = $derived(saved.own[account] ?? {})
  let ap = $derived(own.ap ?? auto.ap)
  let stats = $derived.by((): Stats => {
    const { ap: _, ...rest } = own
    return { ...auto.stats, ...rest }
  })
  let breed = $derived(saved.breeds[account] ?? 0)
  let distance = $derived(saved.distance ?? 0)
  let known = $derived(spells(breed, level))
  let near = $derived(known.filter((s) => !distance || (s.minRange <= distance && distance <= s.range) || !s.normal.length))
  let boss = $derived(bosses.find((b) => b.id === saved.boss))
  let turn = $derived(bestTurn(near, stats, ap, boss))
  let plain = $derived(bestTurn(near, stats, ap, boss, false))
  let ranked = $derived(near.map((s) => ({ s, hit: damage(s, stats, boss) })).filter((r) => r.hit > 0).sort((a, b) => b.hit / b.s.ap - a.hit / a.s.ap).slice(0, 12))
  const value = (k: Key) => (k === 'ap' ? ap : stats[k])
  function setOwn(k: Key, text: string) {
    // Champ vidé : la valeur calculée revient.
    if (!text.trim()) { delete (saved.own[account] ??= {})[k]; save(); return 'keep' as const }
    const n = parseCount(text, 0, k === 'ap' ? 20 : 20_000)
    if (n === null) return false
    ;(saved.own[account] ??= {})[k] = n
    save()
  }
</script>

<Frame title="Tour de jeu" state={app} pinned={app.settings.panels.turn.pinned}>
  <div class="row"><span class="grow">Personnage</span>
    <select aria-label="Personnage" value={account} onchange={(e) => { saved.account = e.currentTarget.value; save() }}>{#each people as p (p)}<option>{p}</option>{:else}<option>Moi</option>{/each}</select></div>
  <div class="row"><span class="grow">Classe</span>
    <select aria-label="Classe" value={breed} onchange={(e) => { saved.breeds[account] = Number(e.currentTarget.value); save() }}><option value={0}>à choisir</option>{#each classes as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select></div>
  <div class="row"><span class="grow">Cible</span>
    <select aria-label="Cible" value={saved.boss ?? 0} onchange={(e) => { saved.boss = Number(e.currentTarget.value); save() }}><option value={0}>sans résistance</option>{#each bosses as b (b.id)}<option value={b.id}>{b.name}</option>{/each}</select></div>
  <div class="row"><span class="grow">Distance de la cible, 0 : peu importe</span><Field label="Distance de la cible" value={String(distance)} commit={(t) => { const n = parseCount(t, 0, 63); if (n === null) return false; saved.distance = n; save() }} /></div>

  {#if !breed}<p class="mut">Choisis la classe une seule fois par personnage.</p>
  {:else if !turn.casts.length}<p class="mut">{boss && Math.min(...boss.percent) >= 100 ? `${boss.name} est invulnérable tant que sa mécanique n'est pas faite. Choisis « sans résistance ».` : 'Aucun sort de dégâts possible à cette distance.'}</p>
  {:else}
    <h3>Meilleur tour, {turn.ap} PA</h3>
    {#each turn.casts as c, i (i)}
      <div class="row"><span class="grow">{c.times > 1 ? `${c.times} × ` : ''}{c.spell.name}{c.spell.depends ? ' *' : ''}</span><span class="mut">{c.spell.ap * c.times} PA</span><span class="num">{c.each ? kamas(Math.round(c.each * c.times)) : 'boost'}</span></div>
    {/each}
    <p class="total"><span class="grow">Dégâts moyens</span><b>{kamas(Math.round(turn.total))}</b></p>
    {#if turn.total > plain.total + 1}<p class="mut">Sans se booster d'abord : {kamas(Math.round(plain.total))}.</p>{/if}
    {#if boss}<p class="mut">{boss.name} : {kamas(boss.life)} PV, soit {plural(Math.ceil(boss.life / Math.max(1, turn.total)), 'tour')} à ce rythme.</p>{/if}
    <details><summary>Sorts les plus rentables par PA</summary>
      {#each ranked as { s, hit } (s.id)}<div class="row"><span class="grow">{s.name}{s.depends ? ' *' : ''}</span><span class="mut">{s.ap} PA, portée {s.minRange === s.range ? s.range : `${s.minRange} à ${s.range}`}</span><span class="num">{kamas(Math.round(hit))}</span></div>{/each}
    </details>
  {/if}
  <details><summary>Caractéristiques {outfit ? "d'après ta tenue" : 'à la main'}</summary>
    <div class="row"><span class="grow">Niveau</span><Field label="Niveau" value={String(level)} commit={(t) => { const n = parseCount(t, 1, 200); if (n === null) return false; saved.levels[account] = n; save() }} /></div>
    {#each names as [k, name] (k)}<div class="row"><span class="grow">{name}</span>{#if own[k] !== undefined}<span class="mut">corrigé</span>{/if}<Field label={name} value={String(value(k))} commit={(t) => setOwn(k, t)} /></div>{/each}
    <p class="mut">{outfit ? `Équipement et panoplies reçus ${outfit.at ? ago(outfit.at) : ''}, mis à jour à la connexion et à l'ouverture de l'HDV. Points et parchemin mis dans ton élément le plus fort.` : "Avec l'écoute réseau, ta tenue se remplit toute seule à la connexion."} Vide un champ pour revenir au calcul.</p>
  </details>
  <p class="mut">Sur une seule cible, critiques compris. * : ce sort frappe aussi sous condition, sans que ce soit compté. L'arme et les boosts complexes n'y sont pas.</p>
</Frame>

<style>
  p { margin: 6px 0; }
  select { max-width: 170px; }
  .total { display: flex; gap: 10px; font-size: 16px; }
  .total b { color: var(--ac); }
  summary { cursor: pointer; padding: 6px 0; }
</style>
