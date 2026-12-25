<script lang="ts">
  import { type AppState, backend } from '../api'
  import { copy, toast } from './CopyName.svelte'
  import Field from './Field.svelte'
  import { kamas, parseCount, plural } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  type Verdict = 'best' | 'noAverage' | 'unread' | { change: number } | { tooLow: number } | { tooFar: number } | { moved: number }
  interface Note { name: string; item: number; lot: number; price: number; verdict: Verdict; count: number }
  interface Status { running: boolean; checking: boolean; account: string; changes: number; notes: Note[]; end: string | null; finished: boolean; can_apply: boolean }
  const live = changes()
  let status = $state.raw<Status | null>(null)
  let error = $state('')
  /** Lignes décochées par le joueur. */
  let off = $state<string[]>([])
  /** Le minimum a changé depuis la vérification, ou elle a déjà servi. */
  let stale = $state(false)
  let rules = $state({ floor: 70, most: 30, ...read() })
  function read(): object { try { return JSON.parse(localStorage.getItem('sell') ?? '{}') } catch { return {} } }
  $effect(() => {
    void live.count
    void backend.invoke<Status>('sell_status').then((s) => (status = s))
  })
  const target = (n: Note) => (typeof n.verdict === 'object' && 'change' in n.verdict ? n.verdict.change : null)
  let lowered = $derived((status?.notes ?? []).filter((n) => target(n) !== null))
  let kept = $derived((status?.notes ?? []).filter((n) => target(n) === null))
  const id = (n: Note) => `${n.item}-${n.lot}-${n.price}`
  let fresh = $derived(!!status?.checking && status.finished && !stale && lowered.length > 0)
  let ready = $derived(fresh && !!status?.can_apply)
  let chosen = $derived(lowered.filter((n) => !off.includes(id(n))))
  /** 2 % du nouveau prix, arrondi au-dessus, pour chaque lot. */
  let tax = $derived(chosen.reduce((s, n) => s + n.count * Math.ceil(target(n)! * 0.02), 0))
  let lots = $derived(chosen.reduce((s, n) => s + n.count, 0))
  function why(v: Verdict) {
    if (v === 'best') return 'déjà le moins cher'
    if (v === 'noAverage') return 'prix moyen inconnu, laissé'
    if (v === 'unread') return 'pas lu avec certitude, laissé'
    if ('tooLow' in v) return `il faudrait ${kamas(v.tooLow)}, sous ton minimum`
    if ('tooFar' in v) return `il faudrait ${kamas(v.tooFar)}, plus de 30 % de baisse : à faire toi-même`
    return 'moved' in v ? `le marché est descendu à ${kamas(v.moved)} depuis la vérification` : ''
  }
  function set(name: 'floor' | 'most', text: string, low: number, high: number) {
    const n = parseCount(text, low, high)
    if (n === null) return false
    if (name === 'floor' && n !== rules.floor) stale = true
    rules[name] = n
    try { localStorage.setItem('sell', JSON.stringify(rules)) } catch { /* sans gravité */ }
  }
  async function run(command: string, args: Record<string, unknown>) {
    error = ''
    try { await backend.invoke(command, args) } catch (e) { error = String(e) }
    live.bump()
  }
  async function check() {
    ;[off, stale] = [[], false]
    await run('sell_check', { floor: rules.floor })
  }
  async function apply() {
    stale = true
    await run('sell_apply', { keys: chosen.map(({ item, lot, price }) => ({ item, lot, price })), most: rules.most })
  }
  const toggle = (n: Note) => (off = off.includes(id(n)) ? off.filter((o) => o !== id(n)) : [...off, id(n)])
</script>

<Frame title="Prix de vente" state={app} pinned={app.settings.panels.sell.pinned}>
  {#if !app.settings.panels.network.enabled}
    <p class="warn">Active d'abord l'<b>Écoute réseau</b> dans les réglages : il donne tes ventes et les offres exactes, sans rien lire de travers.</p>
  {:else if status?.running}
    <p><b>{status.checking ? 'Vérification en cours' : 'Changement des prix en cours'}</b>{status.checking ? '' : `, ${plural(status.changes, 'prix changé', 'prix changés')}`}</p>
    <p class="mut">Ne touche à rien. Pour arrêter : Échap, ou bouge la souris.</p>
    <div class="buttons"><button class="btn" onclick={() => backend.invoke('sell_stop')}>Arrêter</button></div>
  {:else}
    <ol>
      <li>Dans Dofus, ouvre l'HDV, onglet <b>Vente</b>, sans rien par-dessus.</li>
      <li>Vérifie : ModuloFus lit tes ventes, sans changer aucun prix.</li>
      {#if status?.can_apply}<li>Décoche ce que tu veux garder, puis applique.</li>{:else}<li>Copie chaque nouveau prix d'un clic, et colle-le dans le jeu.</li>{/if}
    </ol>
    <div class="row"><span class="grow">Jamais sous ce % du prix moyen</span><Field label="Jamais sous ce % du prix moyen" value={String(rules.floor)} commit={(t) => set('floor', t, 30, 100)} /></div>
    {#if status?.can_apply}<div class="row"><span class="grow">Changements au plus</span><Field label="Changements au plus" value={String(rules.most)} commit={(t) => set('most', t, 1, 100)} /></div>{/if}
    <div class="buttons"><button class="btn" onclick={check}>Vérifier mes prix</button>
      {#if ready}<button class="btn" disabled={!chosen.length} onclick={apply}>Appliquer {plural(Math.min(lots, rules.most), 'prix', 'prix')}</button>{/if}</div>
    {#if status?.end}<p class={{ warn: !status.finished }} role="status">{status.end}{status.checking ? '' : ` ${plural(status.changes, 'prix changé', 'prix changés')}.`}</p>{/if}
  {/if}
  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  {#if lowered.length}
    <h3>{status!.checking ? 'À baisser' : status!.finished ? 'Baissés' : 'Commencés'}{status!.account ? `, ${status!.account}` : ''}</h3>
    {#each lowered as n (id(n))}
      <svelte:element this={ready ? 'label' : 'div'} class="row">{#if ready}<input type="checkbox" checked={!off.includes(id(n))} onchange={() => toggle(n)} />{/if}<span class="grow">{n.count > 1 ? `${n.count} × ` : ''}{n.name}{n.lot > 1 ? `, lot de ${kamas(n.lot)}` : ''}</span><span class="mut num">{kamas(n.price)}</span>{#if status!.checking && !status!.can_apply}<button class="to num copy" title="Copier ce prix" aria-label={`Copier ${kamas(target(n)!)}, ${n.name}`} onclick={() => copy(String(target(n)))}>{kamas(target(n)!)}</button>{:else}<span class="num to">{kamas(target(n)!)}</span>{/if}</svelte:element>
    {/each}
    {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
    {#if fresh && !status!.can_apply}<p class="mut">ModuloFus ne change pas encore les prix à ta place. Avant de modifier, regarde qu'une seule vente est cochée dans la liste du jeu.</p>{/if}
    {#if fresh}<p class="mut">Taxe à prévoir : environ {kamas(tax)} kamas, 2 % par changement.</p>{/if}
  {/if}
  {#if kept.length}
    <details><summary>{plural(kept.length, 'prix laissé', 'prix laissés')}</summary>
      {#each kept as n (id(n))}<div class="row"><span class="grow text">{n.name}{n.lot > 1 ? `, lot de ${kamas(n.lot)}` : ''}<br /><span class="mut">{why(n.verdict)}</span></span><span class="num">{kamas(n.price)}</span></div>{/each}
    </details>
  {/if}
  <p class="mut">Ici, ModuloFus clique à ta place. Ankama l'interdit : ton compte peut être banni. À toi de décider.</p>
</Frame>

<style>
  p { margin: 6px 0; }
  ol { margin: 6px 0; padding-left: 20px; }
  .copy { text-decoration: underline dotted; text-underline-offset: 3px; }
  .to { color: var(--ac); font-weight: 650; }
  .text { padding: 4px 0; }
  summary { cursor: pointer; padding: 6px 0; }
</style>
