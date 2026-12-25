<script lang="ts">
  import { type AppState, backend } from '../api'
  import Field from './Field.svelte'
  import { kamas, parseCount, plural } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  type Verdict = 'best' | 'noAverage' | { change: number } | { tooLow: number }
  interface Note { name: string; item: number; lot: number; price: number; verdict: Verdict; count: number }
  interface Status { running: boolean; simulate: boolean; changes: number; notes: Note[]; end: string | null; finished: boolean }
  const live = changes()
  let status = $state.raw<Status | null>(null)
  let error = $state('')
  let rules = $state({ floor: 70, most: 30, ...read() })
  function read(): object { try { return JSON.parse(localStorage.getItem('sell') ?? '{}') } catch { return {} } }
  $effect(() => {
    void live.count
    void backend.invoke<Status>('sell_status').then((s) => (status = s))
  })
  const target = (n: Note) => (typeof n.verdict === 'object' && 'change' in n.verdict ? n.verdict.change : null)
  let lowered = $derived((status?.notes ?? []).filter((n) => target(n) !== null))
  let kept = $derived((status?.notes ?? []).filter((n) => target(n) === null))
  /** 2 % du nouveau prix, arrondi au-dessus, pour chaque lot. */
  let tax = $derived(lowered.reduce((s, n) => s + n.count * Math.ceil(target(n)! * 0.02), 0))
  // Un vrai passage demande d'avoir vu ce qu'il ferait.
  let ready = $derived(!!status?.simulate && status.finished && lowered.length > 0)
  const why = (v: Verdict) => (v === 'best' ? 'déjà le moins cher' : v === 'noAverage' ? 'prix moyen inconnu, laissé' : 'tooLow' in v ? `il faudrait ${kamas(v.tooLow)}, sous ton minimum` : '')
  function set(name: 'floor' | 'most', text: string, low: number, high: number) {
    const n = parseCount(text, low, high)
    if (n === null) return false
    rules[name] = n
    try { localStorage.setItem('sell', JSON.stringify(rules)) } catch { /* sans gravité */ }
  }
  async function start(simulate: boolean) {
    error = ''
    try { await backend.invoke('sell_start', { ...rules, simulate }) } catch (e) { error = String(e) }
    live.bump()
  }
</script>

<Frame title="Prix de vente" state={app} pinned={app.settings.panels.sell.pinned}>
  {#if status?.running}
    <p><b>{status.simulate ? 'Vérification en cours' : 'Changement des prix en cours'}</b>{status.simulate ? '' : `, ${plural(status.changes, 'prix changé', 'prix changés')}`}</p>
    <p class="mut">Ne touche à rien. Pour arrêter : Échap, ou bouge la souris.</p>
    <div class="buttons"><button class="btn" onclick={() => backend.invoke('sell_stop')}>Arrêter</button></div>
  {:else}
    <ol>
      <li>Dans Dofus, ouvre l'HDV, onglet <b>Vente</b>, sans rien par-dessus.</li>
      <li>Vérifie : ModuloFus lit tes ventes, sans changer aucun prix.</li>
      <li>Si la liste te va, applique.</li>
    </ol>
    <div class="row"><span class="grow">Jamais sous ce % du prix moyen</span><Field label="Jamais sous ce % du prix moyen" value={String(rules.floor)} commit={(t) => set('floor', t, 30, 100)} /></div>
    <div class="row"><span class="grow">Changements au plus</span><Field label="Changements au plus" value={String(rules.most)} commit={(t) => set('most', t, 1, 100)} /></div>
    <div class="buttons"><button class="btn" onclick={() => start(true)}>Vérifier mes prix</button>
      {#if ready}<button class="btn" onclick={() => start(false)}>Appliquer</button>{/if}</div>
    {#if status?.end}<p class={{ warn: !status.finished }} role="status">{status.end}{status.simulate ? '' : ` ${plural(status.changes, 'prix changé', 'prix changés')}.`}</p>{/if}
  {/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  {#if lowered.length}
    <h3>{status!.simulate ? 'À baisser' : 'Baissés'}</h3>
    {#each lowered as n, i (i)}
      <div class="row"><span class="grow">{n.count > 1 ? `${n.count} × ` : ''}{n.name}{n.lot > 1 ? `, lot de ${kamas(n.lot)}` : ''}</span><span class="mut num">{kamas(n.price)}</span><span class="num to">{kamas(target(n)!)}</span></div>
    {/each}
    {#if status!.simulate}<p class="mut">Taxe à prévoir : environ {kamas(tax)} kamas, 2 % par changement.</p>{/if}
  {/if}
  {#if kept.length}
    <details><summary>{plural(kept.length, 'prix laissé', 'prix laissés')}</summary>
      {#each kept as n, i (i)}<div class="row"><span class="grow text">{n.name}{n.lot > 1 ? `, lot de ${kamas(n.lot)}` : ''}<br /><span class="mut">{why(n.verdict)}</span></span><span class="num">{kamas(n.price)}</span></div>{/each}
    </details>
  {/if}
  <p class="mut">Ici, ModuloFus clique et tape à ta place. Ankama l'interdit : ton compte peut être banni. À toi de décider.</p>
</Frame>

<style>
  p { margin: 6px 0; }
  ol { margin: 6px 0; padding-left: 20px; }
  .to { color: var(--ac); font-weight: 650; }
  .text { padding: 4px 0; }
  summary { cursor: pointer; padding: 6px 0; }
</style>
