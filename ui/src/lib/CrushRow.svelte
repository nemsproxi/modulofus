<script lang="ts">
  import type { Crushed } from '../workshop'
  import { percent, signed } from './format'
  import Line from './Line.svelte'

  /** `sale` : le coût est ce que donnerait la vente de l'objet. */
  let { c, sale = false, open }: { c: Crushed; sale?: boolean; open: (id: number) => void } = $props()
  let gain = $derived(c.cost === null ? null : c.best - c.cost)
  let line = $derived(!c.coef ? 'Coefficient inconnu' : c.trust === 'unknown' ? 'Coefficient trop vieux'
    : c.trust === 'old' ? `${percent(c.coef.value)}, à vérifier` : sale ? (gain !== null && gain <= 0 ? 'À vendre' : `À briser${c.focus ? `, focus ${c.focus}` : ''}`) : `${percent(c.coef.value)}${c.focus ? `, focus ${c.focus}` : ''}`)
  let sure = $derived(c.trust !== 'unknown' && gain !== null)
</script>

<Line icon={c.item.icon} name={c.item.name} run={() => open(c.item.id)} {line} good={sure && gain! > 0 && c.trust === 'fresh'}
  value={sure ? `${c.trust === 'old' ? '≈ ' : ''}${signed(gain!)}` : c.breakEven !== null ? `dès ${percent(c.breakEven)}` : 'prix ?'} />
