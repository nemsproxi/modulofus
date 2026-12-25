<script lang="ts">
  import { backend, type AppState } from '../api'
  import type { Item, Prefs, Sheet, Shopping } from '../workshop'
  import CopyName, { toast } from './CopyName.svelte'
  import { kamas, lots, signed } from './format'
  import Frame from './Frame.svelte'
  import { changes } from './live.svelte'
  import PrefsView from './PrefsView.svelte'
  import SheetView from './SheetView.svelte'

  let { state: app }: { state: AppState } = $props()
  const live = changes()
  const tabs = { sheet: 'Fiche', ranking: 'Classement', shopping: 'Courses', prefs: 'Calcul' }
  let tab = $state<keyof typeof tabs>('sheet')
  let query = $state('')
  let resources = $state(false)
  let found = $state.raw<Item[] | null>(null)
  let selected = $state<number | null>(null)
  let prefs = $state.raw<Prefs | null>(null)
  let ranking = $state.raw<Sheet[]>([])
  let shopping = $state.raw<Shopping | null>(null)

  $effect(() => {
    void live.count
    void backend.invoke<Prefs>('craft_prefs').then((p) => (prefs = p))
    if (tab === 'ranking') void backend.invoke<Sheet[]>('craft_ranking').then((r) => (ranking = r))
    if (tab === 'shopping') void backend.invoke<Shopping>('craft_shopping').then((s) => (shopping = s))
  })
  $effect(() => {
    const [text, craftable] = [query, !resources]
    if (!text.trim()) { found = null; return }
    void backend.invoke<Item[]>('craft_search', { text, craftable }).then((r) => { if (text === query) found = r })
  })

  function open(id: number) { selected = id; query = ''; tab = 'sheet' }
  async function set(command: string, id: number, input: HTMLInputElement, before: number) {
    const quantity = Number(input.value.replace(/\s/g, '') || 0)
    if (!Number.isSafeInteger(quantity) || quantity < 0) { input.value = String(before); return }
    if (quantity !== before) { await backend.invoke(command, { id, quantity }); live.bump() }
  }
</script>

{#snippet quantity(command: string, label: string, id: number, value: number)}
  <input class="small" inputmode="numeric" autocomplete="off" aria-label={label} title={label} placeholder="0" value={value || ''}
    onkeydown={(e) => e.key === 'Enter' && set(command, id, e.currentTarget, value)} onblur={(e) => set(command, id, e.currentTarget, value)} />
{/snippet}

<Frame title="Prix & craft" state={app} pinned={app.settings.panels.craft.pinned}>
  <div role="tablist" class="tabs">
    {#each Object.entries(tabs) as [id, name] (id)}
      <button role="tab" aria-selected={tab === id} onclick={() => (tab = id as keyof typeof tabs)}>{name}</button>
    {/each}
  </div>

  {#if tab === 'sheet'}
    <input type="search" placeholder="Chercher un objet" aria-label="Chercher un objet" autocomplete="off" bind:value={query}
      onkeydown={(e) => e.key === 'Enter' && found?.[0] && open(found[0].id)} />
    {#if found}
      <label class="row"><span class="grow mut">Ressources aussi</span><input type="checkbox" bind:checked={resources} /></label>
      {#each found as item (item.id)}
        <button class="row result link" onclick={() => open(item.id)}><span class="grow">{item.name}</span><span class="mut">{item.kind}, niv. {item.level}</span></button>
      {:else}<p class="mut">Aucun objet trouvé</p>{/each}
    {:else if selected !== null}
      {#key selected}<SheetView id={selected} oldAfter={prefs?.oldAfter ?? 24} />{/key}
    {:else}<p class="mut">Cherche un objet pour comparer son craft et son prix HDV.</p>{/if}
  {:else if tab === 'ranking'}
    <ul>
      {#each ranking as s (s.item.id)}
        <li class="row"><button class="grow link" onclick={() => open(s.item.id)}>{s.item.name}</button>
          {#if s.profit !== null}
            {#if s.craft.old || s.priceOld}<span class="mut">prix anciens</span>{/if}
            <span class={['num', { gain: s.profit > 0 }]}>{signed(s.profit)}</span>
          {:else}<span class="mut">incomplet</span>{/if}</li>
      {:else}<li class="mut">Suis des objets avec l'étoile de leur fiche : ils seront classés ici.</li>{/each}
    </ul>
    {#if ranking.length}<p class="mut">Bénéfice par craft en kamas, après taxe</p>{/if}
  {:else if tab === 'shopping' && shopping}
    {#if shopping.basket.length}
      <h3>Objectif</h3>
      {#each shopping.basket as { item, quantity: n } (item.id)}
        <div class="row"><button class="grow link" onclick={() => open(item.id)}>{item.name}</button>{@render quantity('craft_set_basket', `Quantité : ${item.name}`, item.id, n)}</div>
      {/each}
      <h3 class="split"><span>À acheter</span><span>Possédé</span></h3>
      {#each shopping.buy as { item, quantity: n, cost } (item.id)}
        <div class="row"><span class="grow">{kamas(n)} × <CopyName name={item.name} /><br />
          <span class="mut">{cost.missing ? 'prix inconnu' : `${cost.estimated ? '≈ ' : ''}${kamas(cost.total)}${cost.lots.length ? `, lots : ${lots(cost.lots)}` : ''}`}</span></span>
          {@render quantity('craft_set_stock', `Possédé : ${item.name}`, item.id, shopping.stock[item.id] ?? 0)}</div>
      {/each}
      <h3>À fabriquer</h3>
      {#each shopping.craft as { item, quantity: n } (item.id)}<div class="row"><span class="grow">{kamas(n)} × <CopyName name={item.name} /></span></div>{/each}
      <p class="sum" data-testid="shopping-total"><b>Total</b><b class="num">{shopping.estimated ? '≈ ' : ''}{kamas(shopping.total)} kamas</b></p>
      {#if shopping.missing}<p class="warn">Total incomplet : {shopping.missing} prix inconnu{shopping.missing > 1 ? 's' : ''}</p>{/if}
      {#if shopping.old}<p class="warn">Au moins un prix date de plus de {prefs?.oldAfter ?? 24} h</p>{/if}
    {:else}<p class="mut">Ajoute des objets depuis leur fiche, avec « À crafter ».</p>{/if}
  {:else if tab === 'prefs' && prefs}
    <PrefsView {prefs} saved={live.bump} />
  {/if}
  {#if toast.text}<p class="toast" role="status">{toast.text}</p>{/if}
</Frame>

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  .result { width: 100%; }
  .gain { color: var(--ac); }
  .split { display: flex; justify-content: space-between; }
</style>
