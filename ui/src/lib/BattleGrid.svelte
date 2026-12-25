<script lang="ts">
  import { aim, CELLS, center, mirror, type Turn } from './grid'

  let me = $state<number | null>(null)
  let target = $state<number | null>(null)
  let placing = $state<'me' | 'target'>('me')
  // Un quart de tour dans un sens en vaut trois dans l'autre.
  let choice = $state('0')
  let turn = $derived(parseInt(choice) as Turn)
  const cells = Array.from({ length: CELLS }, (_, c) => {
    const { x, y } = center(c)
    return `${x - 0.5},${y} ${x},${y - 0.25} ${x + 0.5},${y} ${x},${y + 0.25}`
  })
  let ready = $derived(me !== null && target !== null && me !== target)
  let mine = $derived(ready ? mirror(me!, target!) : null)
  let theirs = $derived(ready ? mirror(target!, me!) : null)
  let shot = $derived(ready && turn ? aim(me!, target!, turn) : null)
  function put(cell: number) {
    if (placing === 'me') { me = cell; placing = 'target' } else target = cell
  }
</script>

<div class="row">
  <label><input type="radio" value="me" bind:group={placing} /> Moi</label>
  <label class="grow"><input type="radio" value="target" bind:group={placing} /> Cible</label>
  <select aria-label="Confusion" bind:value={choice}>
    <option value="0">sans confusion</option><option value="1">1 Pi/2 horaire</option><option value="2">2 Pi/2, demi-tour</option><option value="3">3 Pi/2 horaire</option><option value="3 anti">1 Pi/2 contre horaire</option><option value="1 anti">3 Pi/2 contre horaire</option>
  </select>
</div>
<svg viewBox="-0.05 -0.05 14.6 10.35" role="group" aria-label="Grille de combat">
  {#each cells as points, c (c)}
    <!-- 560 cases : la tabulation ne s'y arrête pas. -->
    <polygon {points} role="button" tabindex="-1" aria-label="Case {c}" onclick={() => put(c)} onkeydown={(e) => e.key === 'Enter' && put(c)}
      class={{ me: c === me, target: c === target, mine: c === mine, theirs: c === theirs, aim: c === shot }} />
  {/each}
</svg>
{#if !ready}<p class="mut">Clique ta case, puis celle de la cible.</p>
{:else}
  {#if turn}<p><span class="dot aim"></span> {shot === null ? 'Aucune case ne permet de toucher la cible avec cette confusion.' : 'Case à viser pour toucher la cible'}</p>{/if}
  <p><span class="dot mine"></span> {mine === null ? 'Ta symétrie autour de la cible sort de la grille' : 'Où tu arrives si tu es renvoyé autour de la cible'}</p>
  <p><span class="dot theirs"></span> {theirs === null ? 'Sa symétrie autour de toi sort de la grille' : 'Où la cible arrive si elle est renvoyée autour de toi'}</p>
  <p class="mut">Pour le Comte Harebourg : regarde la case bleue pendant l'Alternance, la case orange pendant la Mi-temps. Les murs ne sont pas connus. L'angle de la confusion se lit en jeu, sur ton personnage : seuls les quarts de tour (Pi/2) sont gérés, pas les Pi/4.</p>
{/if}

<style>
  svg { display: block; width: 100%; margin: 8px 0; }
  polygon { fill: var(--bg2, transparent); stroke: var(--line); stroke-width: 0.03; cursor: pointer; }
  polygon:hover { stroke: var(--tx); }
  /* Le contour habituel serait dessiné à l'échelle de la grille. */
  polygon:focus { outline: none; }
  .me { fill: #f2f4ec; }
  .target { fill: #e0573e; }
  .mine { fill: #6aa9e9; }
  .theirs { fill: #e9a23b; }
  .aim { fill: var(--ac); }
  .dot { display: inline-block; width: 10px; height: 10px; border-radius: 2px; }
  .dot.mine { background: #6aa9e9; } .dot.theirs { background: #e9a23b; } .dot.aim { background: var(--ac); }
  p { margin: 4px 0; }
  label { padding-right: 10px; }
</style>
