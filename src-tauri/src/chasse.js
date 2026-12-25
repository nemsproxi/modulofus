// Page de chasse au trésor de DofusDB : masque la fenêtre de confidentialité et le badge reCAPTCHA, qui recouvrent l'outil.
// Rien n'est accepté ni refusé : la question est seulement cachée, et la protection continue de fonctionner.
(() => {
  if (!/(^|\.)dofusdb\.fr$/.test(location.hostname)) return
  const CSS = `.grecaptcha-badge, [id^="ncmp__"], [class^="ncmp__"] { display: none !important }`
  const QUESTION = /vous contrôlez votre confidentialité|you control your privacy|nous demandons votre consentement/i
  const add = () => {
    if (document.getElementById('modulofus') || !document.documentElement) return
    const style = document.createElement('style')
    style.id = 'modulofus'
    style.textContent = CSS
    document.documentElement.append(style)
  }
  const clean = () => {
    add()
    for (const box of document.body?.children ?? []) {
      // Seulement une fenêtre posée par-dessus la page, jamais la page elle-même.
      if (!QUESTION.test(box.textContent)) continue
      const over = [box, ...box.querySelectorAll('*')].find((e) => !e.dataset.masque && getComputedStyle(e).position === 'fixed' && QUESTION.test(e.textContent))
      if (!over) continue
      // Rien d'autre que la fenêtre elle-même : la question peut être posée à l'intérieur de la page.
      over.style.setProperty('display', 'none', 'important')
      over.dataset.masque = '1'
    }
    // La page est parfois figée tant que la question est ouverte.
    for (const e of [document.documentElement, document.body]) if (e && getComputedStyle(e).overflowY === 'hidden') e.style.setProperty('overflow-y', 'auto', 'important')
  }
  let waiting = false
  const soon = () => {
    if (waiting) return
    waiting = true
    setTimeout(() => { waiting = false; clean() }, 150)
  }
  add()
  document.addEventListener('DOMContentLoaded', clean)
  new MutationObserver(soon).observe(document, { childList: true, subtree: true })
})()
