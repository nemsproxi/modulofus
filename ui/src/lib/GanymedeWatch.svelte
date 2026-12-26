<script lang="ts">
  import { autoCopy, copySpot, readStep, type Step } from './ganymede'
  import { changes } from './live.svelte'

  // Suit l'étape en cours quel que soit l'onglet affiché, même masqué.
  const live = changes({ always: true })
  let last: Step | null = null
  $effect(() => {
    void live.count
    void readStep().then((next) => {
      const moved = last && next && (last.guide !== next.guide || last.step !== next.step)
      last = next
      // Le presse-papiers n'est touché qu'au changement d'étape, jamais à l'ouverture.
      if (moved && autoCopy.on && next?.spots.length) copySpot(next.spots[0]).catch(() => {})
    })
  })
</script>
