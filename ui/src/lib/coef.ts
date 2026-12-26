import type { Coef, Crushed } from '../workshop'
import { ago, percent } from './format'

/** « coefficient 213 % il y a 2 h ». */
export const coefOf = (c: Coef) => `coefficient ${percent(c.value)} ${ago(c.at)}`
/** Ce que le calcul a fait d'un vieux relevé. */
export const doubt = (c: Pick<Crushed, 'coef' | 'trust' | 'used'>) =>
  !c.coef || c.trust === 'fresh' ? '' : c.trust === 'old' ? `compté à ${percent(c.used)}` : 'trop vieux pour compter'
/** Relevé de plus d'un jour : à revérifier avant de briser. */
export const stale = (c: Coef | null) => !!c && Date.now() / 1000 - c.at > 86_400
