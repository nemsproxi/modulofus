import type { AppState, ModuleId } from '../api'
import { groups } from './modules'

const KEY = 'accueil'
/** Fenêtres proposées d'emblée. Sans Ventes, aucun prix n'est copié dans l'HDV. */
export const FIRST: ModuleId[] = ['craft', 'trades', 'search', 'windows']
/** Jamais accueilli, et rien d'autre d'actif que ce qui l'est à l'installation. */
export function isNew(app: AppState): boolean {
  try { if (localStorage.getItem(KEY)) return false } catch { return false }
  if (app.whatsNew || app.settings.remembered?.length || app.settings.order.length) return false
  return !groups.some((g) => g.panes.some((p) => p.id !== 'windows' && app.settings.panels[p.id].enabled))
}
export function welcomed() { try { localStorage.setItem(KEY, '1') } catch { /* l'accueil reviendra, sans gravité */ } }
