<script lang="ts">
  import { backend } from '../api'
  import type { Pasted } from '../workshop'
  import { kamas, plural } from './format'
  import ItemPic from './ItemPic.svelte'

  let { saved }: { saved: () => void } = $props()
  let open = $state(false)
  let text = $state('')
  let read = $state.raw<Pasted | null>(null)
  const close = () => { open = false; text = ''; read = null }
  const parse = () => void backend.invoke<Pasted>('craft_read_list', { text }).then((r) => (read = r))
  async function add() {
    await backend.invoke('craft_add_basket', { items: read!.found.map((l) => [l.item.id, l.quantity]) })
    close()
    saved()
  }
</script>

{#if open}
  <textarea aria-label="Liste à ajouter" placeholder={'Un objet ou une panoplie par ligne :\n2x Gelano\nPanoplie du Bouftou'} bind:value={text} oninput={() => (read = null)}></textarea>
  {#if read}
    {#each read.found as { item, quantity } (item.id)}<div class="row"><ItemPic icon={item.icon} /><span class="grow">{kamas(quantity)} × {item.name}</span></div>{/each}
    {#each read.unknown as line, i (i)}<p class="warn">Pas reconnu : {line}</p>{/each}
  {/if}
  <div class="buttons">
    {#if read?.found.length}<button class="btn" onclick={add}>Ajouter {plural(read.found.length, 'objet')}</button>
    {:else}<button class="btn" disabled={!text.trim()} onclick={parse}>Lire</button>{/if}
    <button class="btn" onclick={close}>Annuler</button>
  </div>
{:else}<div class="buttons"><button class="btn" onclick={() => (open = true)}>Coller une liste</button></div>{/if}
