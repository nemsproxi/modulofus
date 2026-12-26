<script lang="ts" module>
  let copied = $state('')
  let timer: ReturnType<typeof setTimeout> | undefined
  export const toast = { get text() { return copied } }
  export async function copy(name: string, note = '') {
    try {
      await navigator.clipboard.writeText(name)
      say(name, note)
    } catch {
      show('Copie impossible', note)
    }
  }
  /** À qui donner un texte copié pour comprendre une panne. */
  export const SEND = "Envoie-le à la personne qui t'a donné ModuloFus"
  /** Annonce une copie faite autrement. */
  export const say = (name: string, note = '') => show(`Copié : ${name}${note}`, note)
  function show(text: string, note: string) {
    copied = text
    clearTimeout(timer)
    timer = setTimeout(() => (copied = ''), note ? 5000 : 1500)
  }
</script>

<script lang="ts">
  let { name }: { name: string } = $props()
</script>

<button class="copy" aria-label={`Copier ${name}`} title="Copier le nom" onclick={() => copy(name)}>{name}</button>

<style>
  .copy { text-decoration: underline dotted var(--mut); text-underline-offset: 3px; overflow-wrap: anywhere; }
  .copy:hover { color: var(--ac); }
</style>
