import { backend } from '../api'
import { say } from './CopyName.svelte'
import { command, spot } from './world'

export interface Step { profile: string; guide: string; step: number; steps: number; spots: { x: number; y: number }[] }
type Spot = Step['spots'][number]
export const readStep = () => backend.invoke<Step | null>('ganymede_step').then((s) => s ?? null, () => null)
export const travelTo = (s: Spot) => command(spot(s.x, s.y))
export async function copySpot(s: Spot) {
  await backend.invoke('copy_text', { text: travelTo(s) })
  say(travelTo(s))
}
export const autoCopy = {
  get on() { try { return localStorage.getItem('ganymede-copy') === '1' } catch { return false } },
  set on(value: boolean) { try { localStorage.setItem('ganymede-copy', value ? '1' : '0') } catch { /* sans gravité */ } },
}
