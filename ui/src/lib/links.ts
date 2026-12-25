import { backend } from '../api'

export const itemPage = (id: number) => `https://dofusdb.fr/fr/database/object/${id}`
export const monsterPage = (id: number) => `https://dofusdb.fr/fr/database/monster/${id}`
export const questPage = (id: number) => `https://dofusdb.fr/fr/database/quest/${id}`
const NOOBS = 'https://www.dofuspourlesnoobs.com/'
/** Page du guide de Dofus pour les Noobs, si son adresse se déduit du nom à coup sûr. Le site écrit les accents et les
 * apostrophes de plusieurs façons : pour ces noms-là, `null`. */
export function guide(name: string): string | null {
  if (name.startsWith('Offrande à ')) return `${NOOBS}calendrier-de-lalmanax.html`
  if (name.startsWith('Chasse au Dopeul ')) return `${NOOBS}chemin-optimal--dopeuls.html`
  return /^[a-z0-9]+( [a-z0-9]+)*$/i.test(name) ? `${NOOBS}${name.toLowerCase().replaceAll(' ', '-')}.html` : null
}
/** Recherche limitée à ce site : elle aboutit pour tous les noms. */
export const searchGuide = (name: string) => `https://www.google.com/search?q=${encodeURIComponent(`site:dofuspourlesnoobs.com ${name}`)}`
export const openSite = (url: string) => void backend.invoke('open_site', { url })
