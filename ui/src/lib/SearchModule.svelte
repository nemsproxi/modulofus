<script lang="ts">
  import { type AppState, backend, sameAction, triggerName } from '../api'
  import Frame from './Frame.svelte'
  import SearchBox from './SearchBox.svelte'

  let { state: app }: { state: AppState } = $props()
  let shortcut = $derived(app.settings.bindings.find(([, a]) => sameAction(a, 'search'))?.[0])
  async function leave(game: boolean) {
    await backend.invoke('hide_window')
    if (game) await backend.invoke('back_to_game')
  }
</script>

<Frame title="Recherche" state={app} pinned={app.settings.panels.search.pinned}>
  <SearchBox {leave} stay />
  <p class="mut">{shortcut ? `${triggerName(shortcut)} ouvre la recherche au milieu de l'écran, à tout moment.` : "Choisis un raccourci dans les réglages pour ouvrir la recherche à tout moment."}</p>
</Frame>

<style>
  p { margin: 10px 0 0; }
</style>
