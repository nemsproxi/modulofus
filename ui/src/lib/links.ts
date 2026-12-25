import { backend } from '../api'

export const itemPage = (id: number) => `https://dofusdb.fr/fr/database/object/${id}`
export const monsterPage = (id: number) => `https://dofusdb.fr/fr/database/monster/${id}`
export const openSite = (url: string) => void backend.invoke('open_site', { url })
