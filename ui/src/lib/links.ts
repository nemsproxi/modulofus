import { backend } from '../api'

export const itemPage = (id: number) => `https://dofusdb.fr/fr/database/object/${id}`
export const monsterPage = (id: number) => `https://dofusdb.fr/fr/database/monster/${id}`
export const questPage = (id: number) => `https://dofusdb.fr/fr/database/quest/${id}`
/** Recherche dans les guides de Dofus pour les Noobs : ses pages n'ont pas d'adresse qu'on puisse deviner. */
export const guide = (name: string) => `https://www.dofuspourlesnoobs.com/search?q=${encodeURIComponent(name)}`
export const openSite = (url: string) => void backend.invoke('open_site', { url })
