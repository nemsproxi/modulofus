<script lang="ts">
  import { icons, type IconName } from './icons'

  let { name }: { name: IconName } = $props()
</script>

<!-- eslint-disable-next-line svelte/no-at-html-tags : dessins écrits dans `icons.ts`, jamais reçus. -->
<svg class="ic" viewBox="0 0 24 24" aria-hidden="true">{@html icons[name]}</svg>
