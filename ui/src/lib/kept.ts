/** Objets que le joueur ne veut ni vendre ni briser, retenus sur ce PC pour toutes les fenêtres. */
export function readKept(): number[] { try { return JSON.parse(localStorage.getItem('gardes') ?? '[]') } catch { return [] } }
export function writeKept(list: number[]) { try { localStorage.setItem('gardes', JSON.stringify(list)) } catch { /* choix perdu à la fermeture, sans gravité */ } }
