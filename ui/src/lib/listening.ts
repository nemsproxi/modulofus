import type { AppState } from '../api'

export const LOST = "L'écoute réseau ne comprend plus Dofus. Il faut une nouvelle version de ModuloFus."
/** Qui donne les prix en attendant. */
export const relay = (app: AppState) => app.settings.panels.screen.enabled
  ? "La lecture automatique prend le relais."
  : "Plus rien n'est à jour : active la lecture automatique."
