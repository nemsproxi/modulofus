<script lang="ts">
  /** Rappels sous un résultat : un prix douteux, estimé ou ancien ne doit jamais passer inaperçu. */
  let { suspicious = false, estimated = false, old = false, oldAfter }:
    { suspicious?: boolean; estimated?: boolean; old?: boolean; oldAfter: number } = $props()
</script>

{#if suspicious || old || estimated}
  <p>
    {#if suspicious}<span class="tag soft" title="Un prix utilisé est très différent des précédents : vérifie-le">prix à vérifier</span>{/if}
    {#if old}<span class="tag soft" title={`Au moins un prix date de plus de ${oldAfter} h`}>prix anciens</span>{/if}
    {#if estimated}<span class="tag soft" title="Prix moyen, faute d'offre relevée">≈ prix moyen</span>{/if}
  </p>
{/if}

<style>p { display: flex; flex-wrap: wrap; gap: 4px; margin: 6px 0; }</style>
