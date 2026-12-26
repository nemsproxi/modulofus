import type { ModuleId } from '../api'

/** Une fenêtre, et ses onglets s'il y en a plusieurs. Même répartition que `ModuleId::home` dans le moteur. */
export interface Pane { id: ModuleId; name: string; tabs?: { id: ModuleId; name: string }[] }
export interface Group { id: 'kamas' | 'monde' | 'aventure' | 'outils'; title: string; panes: Pane[] }

export const groups: Group[] = [
  { id: 'kamas', title: 'Kamas', panes: [
    { id: 'craft', name: 'Prix & craft' },
    { id: 'ideas', name: 'Bons plans', tabs: [{ id: 'ideas', name: 'À crafter' }, { id: 'deals', name: 'À acheter' }, { id: 'stock', name: 'Mon stock' }, { id: 'jobs', name: 'Métiers' }] },
    { id: 'trades', name: 'Ventes', tabs: [{ id: 'trades', name: 'Achats & ventes' }, { id: 'sell', name: 'Prix à mettre' }, { id: 'session', name: 'Session' }] },
    { id: 'crush', name: 'Brisage' },
  ] },
  { id: 'monde', title: 'Monde', panes: [
    { id: 'search', name: 'Recherche', tabs: [{ id: 'search', name: 'Partout' }, { id: 'travel', name: 'Lieux' }, { id: 'quests', name: 'Quêtes' }] },
    { id: 'harvest', name: 'Où trouver', tabs: [{ id: 'harvest', name: 'Récolte' }, { id: 'loot', name: 'Butin' }] },
    { id: 'hunt', name: 'Chasse au trésor' },
  ] },
  { id: 'aventure', title: 'Aventure', panes: [
    { id: 'dungeons', name: 'Donjons' },
    { id: 'almanax', name: 'Almanax' },
    { id: 'ganymede', name: 'Ganymède' },
  ] },
  { id: 'outils', title: 'Outils', panes: [
    { id: 'windows', name: 'Fenêtres & souris' },
    { id: 'notes', name: 'Pense-bête', tabs: [{ id: 'notes', name: 'Notes' }, { id: 'timers', name: 'Minuteurs' }] },
  ] },
]

/** Ce qui travaille seul, sans fenêtre : réglé dans la fenêtre principale. */
export const background: { id: 'network' | 'screen' | 'share'; name: string; help: string; /** À savoir avant d'activer. */ risk?: string }[] = [
  { id: 'network', name: 'Écoute réseau', help: 'Prix, stock, kamas et ventes exacts', risk: 'Ankama peut y voir une infraction' },
  { id: 'screen', name: 'Lecture automatique', help: "Lit les prix sur l'image du jeu" },
  { id: 'share', name: 'Prix partagés', help: 'Avec les joueurs de ton serveur', risk: 'Envoie objet, lot, prix, heure, serveur' },
]

/** Groupe et fenêtre où s'affiche un module. */
export function placeOf(id: string): { group: Group; pane: Pane } | null {
  for (const group of groups) {
    const pane = group.panes.find((p) => p.id === id || p.tabs?.some((t) => t.id === id))
    if (pane) return { group, pane }
  }
  return null
}
