<script lang="ts">
  import type { Snippet } from 'svelte'

  /** Annonce près de la souris, par-dessus le jeu : un dessin dit le résultat, une ligne en grand, une ligne dessous.
   * `ok` : c'est copié. `doubt` : copié, mais à regarder. `hold` : copié, mais rien à faire. `no` : rien de copié. `next` : la suite d'une tournée. */
  let { tone, sign, big, count = '', line = '' }: { tone: 'ok' | 'doubt' | 'hold' | 'no' | 'next'; sign: Snippet; big: string; count?: string; line?: string } = $props()
</script>

<div class={['notice', tone]}>
  <span class="sign">{@render sign()}</span>
  <span class="words"><b><span class="cut">{big}</span>{#if count}<small>{count}</small>{/if}</b>{#if line}<span class="cut">{line}</span>{/if}</span>
</div>

<style>
  /* Un bord noir puis un bord de couleur : l'annonce se détache d'un fond clair comme d'un fond sombre. */
  .notice { --c: #f0c24b; display: flex; height: 58px; border: 1px solid #000; box-shadow: inset 0 0 0 2px var(--c); background: var(--bg); color: var(--ink); overflow: hidden; animation: pop .12s ease-out; }
  .doubt { --c: #ff9a57; }
  .hold { --c: #8fb9ff; }
  .no { --c: #ff7a66; }
  .ok, .doubt { background: var(--c); color: #15181d; }
  .sign { flex: none; display: grid; place-items: center; width: 46px; background: var(--c); color: #15181d; }
  .next .sign { background: none; padding-left: 2px; }
  .sign :global(.ic) { width: 26px; height: 26px; stroke-width: 2.6; }
  .words { flex: 1; display: flex; flex-direction: column; justify-content: center; padding: 0 10px 0 2px; }
  :is(.no, .hold) .words { padding-left: 10px; }
  .next .words { padding-left: 6px; }
  b { display: flex; align-items: baseline; gap: 6px; font-size: 22px; font-weight: 700; line-height: 1.15; font-variant-numeric: tabular-nums; }
  .no b, .next b { font-size: 16px; line-height: 1.25; }
  small { flex: none; font-size: 15px; font-weight: 600; }
  .words > .cut { font-size: 14px; line-height: 1.25; }
  @keyframes pop { from { opacity: 0; transform: translateY(-4px); } }
</style>
