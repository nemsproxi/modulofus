export interface Task { id: number; text: string; repeat: 'never' | 'daily' | 'weekly'; doneOn: string | null }
export interface Timer { id: number; text: string; seconds: number; endsAt: number | null; rang: boolean }
export interface Desk {
  notes: string; tasks: Task[]; timers: Timer[]; favorites: string[]; places: CustomPlace[]
  sessions: Session[]
  /** Archimonstres d'un module retiré : seuls les noms des personnages servent encore. */
  captures?: Record<string, number[]>
  /** Qui a fait l'offrande de ce jour, et qui ne la fait jamais. */
  almanax: { day: string; done: string[]; away: string[] }
}
export interface CustomPlace { id: number; name: string; x: number; y: number }
export interface Session { startedAt: number; endedAt: number | null; before: number; after: number | null; text: string; /** Les kamas viennent du jeu. */ auto?: boolean }

/** Kamas gagnés par heure. `null` sous une minute : le chiffre ne voudrait rien dire. */
export const perHour = (before: number, after: number, seconds: number) =>
  seconds < 60 ? null : Math.round(((after - before) * 3600) / seconds)

/** Jour local, « 2026-12-25 ». */
export const day = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`

/** Une tâche quotidienne se décoche à minuit, une hebdomadaire le lundi. */
export function isDone(task: Task, now = new Date()): boolean {
  if (!task.doneOn) return false
  if (task.repeat === 'never') return true
  if (task.repeat === 'daily') return task.doneOn === day(now)
  const monday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7))
  return task.doneOn >= day(monday)
}

/** « 45 » (minutes), « 1h30 », « 10 min », « 90s ». `null` : illisible. */
export function parseDuration(text: string): number | null {
  const t = text.toLowerCase().replace(/\s/g, '').replace(',', '.')
  const clock = /^(\d+):(\d{2})(?::(\d{2}))?$/.exec(t)
  if (clock) return Number(clock[1]) * 3600 + Number(clock[2]) * 60 + Number(clock[3] ?? 0) || null
  if (/^\d+$/.test(t)) return Number(t) * 60 || null
  // Un nombre sans unité n'est des minutes qu'à la fin : « 1h30 », mais « 1h30s » est 1 h et 30 s.
  const m = /^(?:(\d+(?:\.\d+)?)h)?(?:(\d+)(?:min|mn|m|$))?(?:(\d+)s)?$/.exec(t)
  if (!t || !m) return null
  return Math.round(Number(m[1] ?? 0) * 3600) + Number(m[2] ?? 0) * 60 + Number(m[3] ?? 0) || null
}

/** Durée dite simplement : « 10 min », « 1 h 30 », « 90 s ». */
export function spoken(seconds: number): string {
  if (seconds < 60 || seconds % 60) return seconds < 600 ? `${seconds} s` : left(seconds)
  const [h, m] = [Math.floor(seconds / 3600), (seconds % 3600) / 60]
  return h ? `${h} h${m ? ` ${String(m).padStart(2, '0')}` : ''}` : `${m} min`
}

/** Temps restant. */
export function left(seconds: number): string {
  const s = Math.max(0, Math.ceil(seconds))
  const [d, h, m] = [Math.floor(s / 86400), Math.floor((s % 86400) / 3600), Math.floor((s % 3600) / 60)]
  if (d) return `${d} j ${h} h`
  const two = (n: number) => String(n).padStart(2, '0')
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`
}
