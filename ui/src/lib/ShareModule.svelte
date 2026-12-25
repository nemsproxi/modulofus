<script lang="ts">
  import { type AppState, backend } from '../api'
  import { plural } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import Switch from './Switch.svelte'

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

<Frame title="Prix partagés" state={app} pinned={app.settings.panels.share.pinned}>
  {#if status}
    <div class="row"><span class="grow">Partager les prix de l'HDV</span>
      <Switch label="Partager les prix de l'HDV" on={status.on} change={(on) => run('share_set', { on })} /></div>
    <h3>Serveur de chaque personnage</h3>
    {#each people as name (name)}
      <div class="row"><span class="grow">{name}</span>
        <select aria-label="Serveur de {name}" value={status.homes[name] ?? 0} onchange={(e) => run('share_home', { account: name, world: Number(e.currentTarget.value) })}>
          <option value={0}>à choisir</option>{#each worlds as [id, world] (id)}<option value={id}>{world}</option>{/each}</select></div>
    {:else}<p class="mut">Lance Dofus : tes personnages apparaissent ici.</p>{/each}
    {#if Object.keys(status.homes).length && people.some((n) => !status!.homes[n])}<p class="mut">Les prix vus par un personnage sans serveur restent à part : ils ne servent pas à tes calculs.</p>{/if}
    {#if status.on && !status.rooms.length && people.length}<p class="warn">Choisis le serveur d'au moins un personnage pour commencer.</p>{/if}
    {#if status.on && status.rooms.length}
      <h3>Reçu depuis 24 heures</h3>
      {#each status.rooms as r (r.world)}<div class="row"><span class="grow">{nameOf(r.world)}</span><span class="mut">{r.prices ? `${plural(r.prices, 'prix', 'prix')} de ${plural(r.players, 'joueur')}` : "rien pour l'instant"}</span></div>{/each}
    {/if}
    {#if status.market}<p>Tes calculs utilisent les prix de <b>{nameOf(status.market)}</b>. Ils suivent l'HDV du personnage que tu regardes.</p>{/if}
    {#if error || (status.on && status.error)}<p class="warn" role="alert">{error || status.error}</p>{/if}
  {/if}
  <p class="mut">Partagé : l'objet, la taille du lot, le prix, l'heure et le serveur de jeu, avec une empreinte anonyme qui change chaque jour. Jamais tes pseudos, tes kamas, ton stock ni tes ventes. Un personnage sans serveur ne partage rien.</p>
  <p class="mut">Le prix d'un autre joueur sert quand le tien manque ou a vieilli. Les prix absurdes sont écartés, mais tout le monde peut en envoyer : vérifie en HDV avant un gros achat.</p>
</Frame>

<style>
  p { margin: 6px 0; }
  select { max-width: 150px; }
</style>
