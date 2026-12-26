<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount } from 'svelte'
  import { inTauri, type AppState } from '../api'
  import type { Glance } from '../workshop'
  import type { Copied, Notice, Said } from '../workshop'
  import CopiedView from './CopiedView.svelte'
  import GlanceView from './GlanceView.svelte'
  import Icon from './Icon.svelte'
  import NextView from './NextView.svelte'
  import Plain from './Notice.svelte'

  // Mêmes propriétés que les autres fenêtres.
  let { state: _ }: { state: AppState } = $props()
  const demo: Glance = { id: 0, name: 'Exemple', craftable: true, craft: 23960, craftEstimated: false, missing: 0, market: 41500, marketAt: Date.now() / 1000 - 7200, average: 42000, old: false }
  let glance = $state.raw<Glance | null>(inTauri ? null : demo)
  let copied = $state.raw<Copied | Notice | Said | null>(null)
  onMount(() => {
    const stop = inTauri ? getCurrentWindow().listen<Glance | null>('glance', (e) => (glance = e.payload)) : null
    const other = inTauri ? getCurrentWindow().listen<Copied | Notice | Said | null>('copied', (e) => (copied = e.payload)) : null
    return () => { void stop?.then((f) => f()); void other?.then((f) => f()) }
  })
</script>

{#if copied && 'leg' in copied}<NextView next={copied} />
{:else if copied && 'big' in copied}<Plain tone="ok" big={copied.big} line={copied.line}>{#snippet sign()}<Icon name="check" />{/snippet}</Plain>
{:else if copied}<CopiedView {copied} />{:else if glance}<GlanceView {glance} />{/if}
