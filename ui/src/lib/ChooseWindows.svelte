<script lang="ts">
  import { backend, type AppState } from '../api'

  let { state: app }: { state: AppState } = $props()
  /** Seulement ce que le joueur a changé : une fenêtre ouverte entre-temps ne touche pas au reste. */
  let changed = $state<Record<number, boolean>>({})
  const checked = (id: number, suggested: boolean) => changed[id] ?? suggested
  let ids = $derived(app.candidates.filter((c) => checked(c.id, c.suggested)).map((c) => c.id))
</script>

{#if app.candidates.length}
  <p class="ask">Quelles fenêtres sont tes personnages ?</p>
  {#each app.candidates as c (c.id)}
    <label class="row">
      <input type="checkbox" checked={checked(c.id, c.suggested)} onchange={(e) => (changed[c.id] = e.currentTarget.checked)} />
      <span class="grow text"><b class="cut">{c.name ?? 'Écran de connexion'}</b><span class="mut cut" title={c.title}>{c.title}</span></span>
    </label>
  {/each}
{:else}
  <p class="ask">Quelles fenêtres sont tes personnages ?</p>
  <p class="empty" title="Une fenêtre est reconnue à la version « 3. » de son titre"><b>Ouvre Dofus : il s'affichera ici</b></p>
{/if}
<div class="actions">
  {#if app.candidates.length}
    <button class="btn main" disabled={!ids.length} onclick={() => backend.invoke('choose_windows', { ids })}>Valider ({ids.length})</button>
  {/if}
  <button class="btn" onclick={() => backend.invoke('skip_choice')}>Plus tard</button>
</div>

<style>
  .ask { margin: 4px 0 6px; font-weight: 650; }
  .text { padding: 5px 0; }
  label { cursor: pointer; }
  .actions { display: flex; align-items: center; gap: 6px; margin-top: 8px; }
  .actions .btn:not(.main) { flex: none; }
  .main { background: var(--ac); color: var(--ac-ink); font-weight: 700; }
  .main:disabled { opacity: .4; }
</style>
