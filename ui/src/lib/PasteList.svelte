<script lang="ts">
  import { backend } from '../api'
  import type { Pasted } from '../workshop'
  import { kamas, plural } from './format'
  import Icon from './Icon.svelte'
  import ItemPic from './ItemPic.svelte'

  let { saved }: { saved: () => void } = $props()
  let open = $state(false)
  let field = $state<HTMLTextAreaElement>()
  // Prêt à coller.
  $effect(() => field?.focus())
  let text = $state('')
  let read = $state.raw<Pasted | null>(null)
  const close = () => { open = false; text = ''; read = null }
  // Lue dès qu'elle est collée.
  $effect(() => {
    const wanted = text
    if (!wanted.trim()) { read = null; return }
    void backend.invoke<Pasted>('craft_read_list', { text: wanted }).then((r) => { if (wanted === text) read = r })
  })
  const drop = (id: number) => (read = { ...read!, found: read!.found.filter((l) => l.item.id !== id) })
  async function add() {
    await backend.invoke('craft_add_basket', { items: read!.found.map((l) => [l.item.id, l.quantity]) })
    close()
    saved()
  }
</script>

{#if open}
  <textarea bind:this={field} aria-label="Liste à ajouter" placeholder={'Un objet ou une panoplie par ligne :\n2x Gelano\nPanoplie du Bouftou'} bind:value={text}></textarea>
  {#if read}
    {#each read.found as { item, quantity } (item.id)}<div class="row"><ItemPic icon={item.icon} /><span class="grow">{kamas(quantity)} × {item.name}</span>{#if read.owned[item.id]}<span class="mut">tu en as {kamas(read.owned[item.id])}</span>{/if}<button class="x" aria-label={`Retirer : ${item.name}`} title="Retirer" onclick={() => drop(item.id)}><Icon name="close" /></button></div>{/each}
    {#each read.unknown as line, i (i)}<p class="warn">Pas reconnu : {line}</p>{/each}
  {/if}
  <div class="ends">
    {#if read?.found.length}<button class="btn main" onclick={add}>Ajouter {plural(read.found.length, 'objet')}</button>{/if}
    <button class="btn" onclick={close}>Annuler</button>
  </div>
{:else}<div class="buttons"><button class="btn" onclick={() => (open = true)}>Coller une liste</button></div>{/if}

<style>
  .ends { display: flex; align-items: center; gap: 6px; margin: 6px 0; }
  .ends .main { flex: 1; margin: 0; }
</style>
