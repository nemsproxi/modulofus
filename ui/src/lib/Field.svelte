<script lang="ts">
  /** Champ de saisie : Entrée ou un clic ailleurs enregistre, Échap annule. */
  let { label, value, commit, placeholder = '0', small = true, mode = 'numeric' }: {
    label: string; value: string; placeholder?: string; small?: boolean; mode?: 'numeric' | 'decimal'
    /** Rend faux si le texte est refusé : l'ancienne valeur revient, sauf si `keep` est rendu. */
    commit: (text: string) => boolean | 'keep' | void
  } = $props()

  function save(input: HTMLInputElement) {
    // Le joueur est passé au jeu en pleine saisie : le champ reste actif dans la page, on attend son retour.
    if (document.activeElement === input) return
    if (input.value.trim() === value.trim()) return
    if (commit(input.value) === false) input.value = value
  }
  function keys(e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (e.key === 'Escape') e.currentTarget.value = value
    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur()
  }
</script>

<input class={{ small }} inputmode={mode} autocomplete="off" aria-label={label} title={label} {placeholder} {value}
  onkeydown={keys} onblur={(e) => save(e.currentTarget)} />
