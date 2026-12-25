<script lang="ts">
  import type { AppState, ModuleId } from '../api'
  import { setPlace } from './shell.svelte'
  import { load, ready, type View as Loaded } from './views'

  /** L'identifiant ne change pas : un autre onglet recrée ce composant. */
  let { id, state: app, embedded = false, select }: { id: ModuleId; state: AppState; embedded?: boolean; select?: (id: ModuleId) => void } = $props()
  // svelte-ignore state_referenced_locally
  let View = $state.raw<Loaded | null>(ready(id))
  // svelte-ignore state_referenced_locally
  setPlace({ id, embedded, select })
  // svelte-ignore state_referenced_locally
  if (!View) void load(id).then((v) => (View = v))
</script>

{#if View}<View state={app} />{/if}
