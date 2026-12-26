/** Objets que le joueur ne veut ni vendre ni briser, choisis dans Mon stock. */
export function readKept(): number[] { try { return JSON.parse(localStorage.getItem('gardes') ?? '[]') } catch { return [] } }
