<script lang="ts">
  /** Détails d'une ligne ouverte. Ceux qui sont vides ne s'affichent pas. */
  let { list }: { list: [name: string, value: string | false | null | undefined, warn?: boolean][] } = $props()
</script>

<dl>{#each list as [name, value, warn] (name)}{#if value}<div><dt>{name}</dt><dd class={{ bad: warn }}>{value}</dd></div>{/if}{/each}</dl>

<style>
  dl { margin: 0; }
  div { display: grid; grid-template-columns: 88px 1fr; gap: 8px; padding: 2px 0; line-height: 1.35; }
  dt { color: var(--mut); font-size: 13px; }
  dd { margin: 0; overflow-wrap: anywhere; }
  .bad { color: var(--warn); }
</style>
