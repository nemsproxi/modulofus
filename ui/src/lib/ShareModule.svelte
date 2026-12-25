<script lang="ts">
  import { type AppState, backend } from '../api'
  import { plural } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import Switch from './Switch.svelte'

  let { state: app }: { state: AppState } = $props()
  interface Status { on: boolean; world: number; prices: number; players: number; error: string | null }
  /** Serveurs de Dofus 3, comme dans `server/worker.js`. */
  const worlds: [number, string][] = [[351, 'Brial'], [353, 'Dakal'], [295, 'Draconiros'], [294, 'Hell Mina'], [291, 'Imagiro'], [501, 'Kidibom'], [355, 'Kourial'], [354, 'Mikhal'], [50, 'Ombre'], [292, 'Orukam'], [350, 'Rafal'], [352, 'Salar'], [800, 'Shukrute'], [290, 'Tal Kasha'], [293, 'Tylezia'], [502, 'Tynril']]
  const live = changes()
  let status = $state.raw<Status | null>(null)
  let error = $state('')
  /** Serveur choisi, pas encore validé par le joueur : rien ne part ni n'arrive pour lui. */
  let asked = $state(0)
  let hint = $state(false)
  const nameOf = (id: number) => worlds.find((w) => w[0] === id)?.[1] ?? ''
  const of = (name: string) => (/^[AEIOUY]/.test(name) ? `d'${name}` : `de ${name}`)
  $effect(() => {
    void live.count
    void backend.invoke<Status>('share_status').then((s) => (status = s))
  })
  async function set(on: boolean, world: number) {
    error = ''
    asked = 0
    hint = false
    try { await backend.invoke('share_set', { on, world }) } catch (e) { error = String(e) }
    live.bump()
  }
</script>

<Frame title="Prix partagés" state={app} pinned={app.settings.panels.share.pinned}>
  {#if status}
    <div class="row"><span class="grow">Serveur de jeu</span>
      <select aria-label="Serveur de jeu" value={asked || status.world} onchange={(e) => { const id = Number(e.currentTarget.value); asked = id === status!.world ? 0 : id }}>
        {#if !status.world}<option value={0}>à choisir</option>{/if}{#each worlds as [id, name] (id)}<option value={id}>{name}</option>{/each}</select></div>
    {#if asked}
      <p class="ask"><b>Tu joues bien sur {nameOf(asked)} ?</b><br /><span class="mut">Un mauvais serveur fausserait les prix de tout le monde.{status.world ? ` Les prix reçus ${of(nameOf(status.world))} seront oubliés.` : ''}</span></p>
      <div class="buttons"><button class="btn" onclick={() => set(status!.on, asked)}>Oui, je joue sur {nameOf(asked)}</button><button class="btn" onclick={() => (asked = 0)}>Non</button></div>
    {/if}
    <div class="row"><span class="grow">Partager les prix de l'HDV</span>
      <Switch label="Partager les prix de l'HDV" on={status.on} change={(on) => { if (status!.world) void set(on, status!.world); else hint = true }} /></div>
    {#if hint && !status.world}<p class="warn">Choisis et valide ton serveur de jeu pour commencer.</p>
    {:else if status.on}<p>{status.prices ? `${plural(status.prices, 'prix', 'prix')} reçus de ${plural(status.players, 'joueur')} depuis 24 heures.` : "Aucun prix reçu pour l'instant. Ouvre l'HDV pour envoyer les premiers."}</p>{/if}
    {#if error || (status.on && status.error)}<p class="warn" role="alert">{error || status.error}</p>{/if}
  {/if}
  <p class="mut">Partagé : l'objet, la taille du lot, le prix, l'heure et le serveur de jeu, avec un numéro anonyme. Jamais ton pseudo, tes kamas, ton stock ni tes ventes. Les prix que tu tapes à la main restent chez toi.</p>
  <p class="mut">Le prix d'un autre joueur sert quand le tien manque ou a vieilli. Les prix absurdes sont écartés, mais tout le monde peut en envoyer : vérifie en HDV avant un gros achat.</p>
</Frame>

<style>
  p { margin: 6px 0; }
</style>
