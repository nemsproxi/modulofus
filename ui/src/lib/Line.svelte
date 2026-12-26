<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import ItemPic from './ItemPic.svelte'
  import type { Mark } from './marks'

  /** Une ligne de liste : image, nom, un chiffre, une seule ligne grise. Le reste s'ouvre dessous, une ligne à la fois.
   * `run` : la ligne mène ailleurs au lieu de s'ouvrir. `sign` : dessin devant la ligne grise. */
  let { key, opened = $bindable(null), icon, id, name, count = '', value = '', good = false, line = '', sign, tag, marks = [], run, side, children }: {
    key?: string | number; opened?: string | number | null; icon?: number; id?: number; name: string; count?: string
    value?: string; good?: boolean; line?: string; sign?: IconName; tag?: string | false | null; marks?: (Mark | false | null | undefined)[]
    run?: () => unknown; side?: Snippet; children?: Snippet
  } = $props()
  let on = $derived(!run && key !== undefined && opened === key)
  const press = () => (run ? void run() : (opened = on ? null : (key ?? null)))
</script>

<div class={['line', { on }]}>
  <button class="hit" aria-expanded={run ? undefined : on} onclick={press}>
    {#if icon !== undefined || id !== undefined}<ItemPic {icon} {id} size={28} />{/if}
    <span class="grow">
      <span class="top"><span class="cut" title={name}>{name}</span>{#if count}<span class="mut">{count}</span>{/if}</span>
      {#if line || tag}<span class="top">{#if tag}<span class="tag soft">{tag}</span>{/if}{#if sign}<span class="sign"><Icon name={sign} /></span>{/if}{#if line}<span class="mut cut" title={line}>{line}</span>{/if}</span>{/if}
    </span>
    {#each marks as m, i (i)}{#if m}<span class="mark" role="img" aria-label={m.text} title={m.text}><Icon name={m.icon} /></span>{/if}{/each}
    {#if value}<b class={['num', { good }]}>{value}</b>{/if}
  </button>
  {#if side}{@render side()}{/if}
</div>
{#if on && children}<div class="open">{@render children()}</div>{/if}

<style>
  .line { display: flex; align-items: center; gap: 6px; margin: 0 -6px; border-bottom: 1px solid var(--line); transition: background .12s; }
  .line:hover, .on { background: var(--lift); }
  .on { border-color: transparent; }
  .hit { flex: 1; display: flex; align-items: center; gap: 8px; min-height: var(--two); padding: 5px 6px; line-height: 1.3; }
  .top { display: flex; align-items: center; gap: 6px; }
  .top > .mut:not(.cut), .tag { flex: none; }
  .sign { flex: none; color: var(--ac); }
  .sign :global(.ic) { width: 15px; height: 15px; }
  b { font-size: 16px; font-weight: 600; }
  .good { color: var(--ac); }
  .open { margin: 0 -6px; padding: 2px 6px 10px 42px; background: var(--lift); animation: arrive .16s ease-out; }
</style>
