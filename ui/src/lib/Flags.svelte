<script lang="ts">
  /** Rappels sous un résultat : un prix douteux, estimé ou ancien ne doit jamais passer inaperçu. */
  let { suspicious = false, estimated = false, old = false, oldAfter }:
    { suspicious?: boolean; estimated?: boolean; old?: boolean; oldAfter: number } = $props()
</script>

{#if suspicious}<p class="warn">Un prix utilisé est très différent des précédents : vérifie-le</p>{/if}
{#if old}<p class="warn">Au moins un prix date de plus de {oldAfter} h</p>{/if}
{#if estimated}<p class="mut flag">≈ : prix moyen, faute d'offre relevée</p>{/if}

<style>.flag { margin: 2px 0 6px; }</style>
