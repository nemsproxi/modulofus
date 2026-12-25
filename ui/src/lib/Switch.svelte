<script lang="ts">
  let { label, on, change }: { label: string; on: boolean; change: (on: boolean) => void } = $props()
</script>

<button role="switch" aria-checked={on} aria-label={label} onclick={() => change(!on)}></button>
