<script lang="ts">
  import { type AppState, backend, sameAction, triggerName } from '../api'
  import Frame from './Frame.svelte'
  import SearchBox, { type Back } from './SearchBox.svelte'

  let { state: app }: { state: AppState } = $props()
  let shortcut = $derived(app.settings.bindings.find(([, a]) => sameAction(a, 'search'))?.[0])
  async function leave(to: Back) {
    await backend.invoke('hide_window')
    if (to === 'game') await backend.invoke('back_to_game')
  }
</script>

<Frame title="Recherche" state={app} pinned={app.settings.panels.search.pinned}
  help={shortcut ? `${triggerName(shortcut)} ouvre la recherche au milieu de l'écran, à tout moment.` : "Choisis un raccourci dans les réglages pour ouvrir la recherche à tout moment."}>
  <SearchBox state={app} {leave} stay />
</Frame>
