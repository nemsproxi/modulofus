import type { AppState } from '../api'

export const LOST = "L'écoute réseau ne comprend plus Dofus, sans doute depuis sa dernière mise à jour. Une nouvelle version de ModuloFus est nécessaire."
/** Qui donne les prix en attendant. */
export const relay = (app: AppState) => app.settings.panels.screen.enabled
  ? "En attendant, la lecture automatique prend le relais : les prix sont lus sur l'image du jeu. « Prix à mettre » ne copie plus rien."
  : "En attendant, active la lecture automatique dans les réglages : tes prix, ton stock et tes ventes ne sont plus mis à jour."
