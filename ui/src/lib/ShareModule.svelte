<script lang="ts">
  import { type AppState, backend } from '../api'
  import { plural } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'

  let { state: app }: { state: AppState } = $props()
  interface Status { on: boolean; homes: Record<string, number>; rooms: { world: number; prices: number; players: number }[]; market: number; error: string | null }
  /** Serveurs de Dofus 3, comme dans `server/worker.js`. */
  const worlds: [number, string][] = [[351, 'Brial'], [353, 'Dakal'], [295, 'Draconiros'], [294, 'Hell Mina'], [291, 'Imagiro'], [501, 'Kidibom'], [355, 'Kourial'], [354, 'Mikhal'], [50, 'Ombre'], [292, 'Orukam'], [350, 'Rafal'], [352, 'Salar'], [800, 'Shukrute'], [290, 'Tal Kasha'], [293, 'Tylezia'], [502, 'Tynril']]
  const nameOf = (id: number) => worlds.find((w) => w[0] === id)?.[1] ?? ''
  const live = changes()
  let status = $state.raw<Status | null>(null)
  let error = $state('')
  $effect(() => {
    void live.count
    void backend.invoke<Status>('share_status').then((s) => (status = s))
  })
  // Ceux qui jouent maintenant d'abord, puis ceux déjà enregistrés.
  let people = $derived([...new Set([...app.accounts.flatMap((a) => a.name || []), ...Object.keys(status?.homes ?? {}).sort()])])
  async function run(command: string, args: Record<string, unknown>) {
    error = ''
    try { await backend.invoke(command, args) } catch (e) { error = String(e) }
    live.bump()
  }
</script>

<Frame title="Prix partagés" state={app} pinned={app.settings.panels.share.pinned}
  help="Partagé : l'objet, le lot, le prix, l'heure et le serveur, avec une empreinte anonyme qui change chaque jour. Un personnage sans serveur ne partage rien, et ses prix ne servent pas à tes calculs. Le prix d'un autre joueur sert quand le tien manque ou a vieilli.">
  {#if status}
    <h3>Serveurs</h3>
    {#each people as name (name)}
      <div class="row"><span class="grow">{name}</span>
        <select aria-label="Serveur de {name}" value={status.homes[name] ?? 0} onchange={(e) => run('share_home', { account: name, world: Number(e.currentTarget.value) })}>
          <option value={0}>à choisir</option>{#each worlds as [id, world] (id)}<option value={id}>{world}</option>{/each}</select></div>
    {:else}<p class="empty"><b>Lance Dofus pour voir tes personnages</b></p>{/each}
    {#if status.on && !status.rooms.length && people.length}<p class="warn">Choisis au moins un serveur</p>{/if}
    {#if status.on && status.rooms.length}
      <h3 title="Depuis 24 heures">Reçu</h3>
      {#each status.rooms as r (r.world)}<div class="line"><span class="grow">{nameOf(r.world)}</span><span class="mut">{r.prices ? `${plural(r.prices, 'prix', 'prix')} de ${plural(r.players, 'joueur')}` : 'rien'}</span></div>{/each}
    {/if}
    {#if status.market}<div class="line" title="Suit l'HDV du personnage que tu regardes"><span class="grow">Prix utilisés</span><b>{nameOf(status.market)}</b></div>{/if}
    {#if error || (status.on && status.error)}<p class="warn" role="alert">{error || status.error}</p>{/if}
  {/if}
  <p class="mut">Jamais tes pseudos, kamas, stock ou ventes</p>
</Frame>

<style>
  p { margin: 6px 0; }
  select { max-width: 150px; }
  .line { display: flex; align-items: center; gap: 10px; min-height: 28px; }
</style>
