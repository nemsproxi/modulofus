#!/usr/bin/env node
// Ouvre chaque fenêtre et chaque onglet dans Chromium, avec un faux moteur à la place de Tauri :
//   node tools/bout-en-bout.mjs [--port 5213] [--seul craft] [--images dossier]
// Demande Playwright et son Chromium, installés à part (`npm i -g playwright && npx playwright install chromium`).
// Pas dans l'intégration continue : à lancer avant une version, ou après un changement d'interface.
//
// Les fenêtres et leurs onglets viennent de `ui/src/lib/modules.ts`, les réponses de `ui/src/test/demo.json`.
import { execSync } from 'node:child_process'
import { mkdirSync, readdirSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createServer } from 'vite'

const option = (name, other) => { const i = process.argv.indexOf(`--${name}`); return i < 0 ? other : process.argv[i + 1] }
const port = Number(option('port', 5213))
const only = option('seul')
const images = option('images')
const root = fileURLToPath(new URL('..', import.meta.url))

function playwright() {
  for (const from of [import.meta.url, join(execSync('npm root -g').toString().trim(), 'x.js')]) {
    try { return createRequire(from)('playwright') } catch { /* essai suivant */ }
  }
  console.error("Playwright n'est pas installé : npm i -g playwright && npx playwright install chromium")
  process.exit(2)
}

// --- Faux moteur ---

const demo = JSON.parse(readFileSync(join(root, 'ui/src/test/demo.json'), 'utf8'))
const now = Math.floor(Date.now() / 1000)
/** Ce que demo.json ne contient pas : mêmes formes que dans `src-tauri/src`. */
const more = {
  round_get: null,
  copy_status: [
    { name: 'Sable Fin', item: 1, lot: 100, lowest: 5000, advice: { put: 4999 }, at: now },
    { name: 'Anneau Ouroboulos', item: 18424, lot: 1, lowest: 30_000, advice: { put: 29_999 }, fair: { price: 45_000, sure: true, better: 3, worse: 12, at: now }, at: now - 30 },
    { name: 'Fer', item: 312, lot: null, lowest: null, advice: null, at: now - 60 },
    { name: 'Gelano', item: 2469, lot: 1, lowest: 10, advice: { tooLow: 9 }, at: now - 90 },
  ],
  sell_status: { running: false, checking: false, account: '', changes: 0, notes: [], end: null, finished: false },
  share_status: { on: true, homes: { 'Kiwi-Bleu': 295 }, rooms: [{ world: 295, prices: 12, players: 2 }], market: 295, error: null },
  ganymede_step: { profile: 'Prune', guide: 'Un guide', step: 2, steps: 9, spots: [{ x: 1, y: -5, zaap: [2, -4] }] },
  craft_worth: [[312, 24, null], [18424, 40670, 23960], [2469, null, null]], diagnostic: 'Diagnostic', copy_journal: 'copie : 1 réussie sur 2', screen_text: 'Texte lu', capture_trigger: null, update_check: null, take_tab: null, take_target: null,
}
const replies = { ...demo, ...more }

const LONG = 'Très-Long-Nom-De-Personnage-Ou-D-Objet Interminable du Bout du Monde'
/** Champs qui sont des dictionnaires : vides, ils restent des dictionnaires. */
const MAPS = ['owned', 'names', 'basket', 'stock', 'yields', 'forced', 'jobLevels', 'kamas', 'captures', 'homes', 'effects']
function change(value, how, key = '') {
  if (Array.isArray(value)) return how === 'vide' ? [] : value.map((v) => change(v, how))
  if (value && typeof value === 'object') {
    if (how === 'vide' && MAPS.includes(key)) return {}
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, change(v, how, k)]))
  }
  if (how === 'long' && ['name', 'account', 'guide', 'text', 'job', 'rune'].includes(key) && typeof value === 'string') return `${LONG} ${value}` // deux personnages n'ont jamais le même nom
  if (how === 'long' && ['price', 'total', 'cost', 'profit', 'gain', 'worth', 'income', 'balance'].includes(key) && typeof value === 'number') return 98_765_432_109
  return value
}
/** demo : de vraies vues. vide : premier lancement. long : noms et prix démesurés. muet : rien n'est trouvé. refus : tout échoue. */
const answers = {
  demo: replies,
  vide: { ...change(replies, 'vide'), ganymede_step: null, fortune_get: null, craft_jobs: demo.craft_jobs },
  long: { ...change(replies, 'long'), round_get: change(demo.round_sale, 'long') }, // une tournée en cours
  muet: {},
  refus: null,
}

/** Arguments obligatoires de chaque commande, lus dans le moteur. */
const needs = {}
for (const file of readdirSync(join(root, 'src-tauri/src')).filter((f) => f.endsWith('.rs'))) {
  const source = readFileSync(join(root, 'src-tauri/src', file), 'utf8')
  for (const [, name, list] of source.matchAll(/#\[tauri::command[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*pub (?:async )?fn (\w+)\(([\s\S]*?)\)\s*(?:->|\{)/g)) {
    // Sans les types entre chevrons : leurs virgules ne séparent pas des arguments.
    let plain = list
    while (/<[^<>]*>/.test(plain)) plain = plain.replace(/<[^<>]*>/g, '')
    needs[name] = [...plain.matchAll(/(?:^|,)\s*(?:mut )?(\w+)\s*:\s*(&?[\w:]+)/g)]
      .filter(([, , type]) => !/^&?(?:tauri::)?(State|AppHandle|Shared|WebviewWindow|Window|Option)$/.test(type.replace(/^.*::(?=\w+$)/, '')))
      .map(([, n]) => n.replace(/_(\w)/g, (_, c) => c.toUpperCase()))
  }
}

/** Tourne dans la page, avant l'appli. */
function engine({ label, replies, state, delay, REFUSAL, needs }) {
  const callbacks = new Map()
  const listeners = new Map()
  let next = 1
  const fake = (window.__faux = {
    calls: [], widths: [], state,
    emit(event, payload) { for (const { handler, name, id } of [...listeners.values()]) if (name === event) callbacks.get(handler)?.({ event, id, payload }) },
    listening: (event) => [...listeners.values()].some((l) => l.name === event),
  })
  const reply = async (command, args) => {
    fake.calls.push(command)
    // Le vrai moteur refuse une commande inconnue ou à laquelle il manque un argument.
    const missing = command.startsWith('plugin:') ? [] : (needs[command]?.filter((n) => args?.[n] === undefined) ?? ['commande inconnue'])
    if (missing.length) { setTimeout(() => { throw new Error(`demande mal formée : ${command}, ${missing.join(', ')}`) }); throw `invalid args for command ${command}` }
    if (command === 'plugin:event|listen') { const id = next++; listeners.set(id, { ...args, name: args.event, id }); return id }
    if (command === 'plugin:event|unlisten') { listeners.delete(args.eventId); return null }
    if (command.startsWith('plugin:')) return null
    if (command === 'fit') { fake.widths.push(args.width); return null }
    if (command === 'get_state') {
      const seen = structuredClone(fake.state) // calculé maintenant, reçu plus tard
      await new Promise((r) => setTimeout(r, delay))
      return seen
    }
    if (command === 'take_tab') { const tab = fake.tab ?? null; fake.tab = null; return tab }
    if (replies === null) throw REFUSAL
    return structuredClone(replies[command] ?? null)
  }
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { label, windowLabel: label } },
    transformCallback(callback) { const id = next++; callbacks.set(id, callback); return id },
    unregisterCallback: (id) => callbacks.delete(id),
    convertFileSrc: (path) => path,
    invoke: reply,
  }
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_, id) => listeners.delete(id) }
}

const REFUSAL = 'Refusé pour essai.'

// --- Contrôles ---

const problems = []
const silent = new Set()
let checks = 0
function check(ok, where, what) {
  checks += 1
  if (!ok) { problems.push(`${where} : ${what}`); console.log(`  ✗ ${where} : ${what}`) }
}

/** De combien il faut faire défiler la page. */
const scrolled = () => Math.max(0, ...[...document.querySelectorAll('main, .page')].filter((e) => /(auto|scroll)/.test(getComputedStyle(e).overflowY)).map((e) => e.scrollHeight - e.clientHeight))

/** Ce qui dépasse de la fenêtre sans pouvoir être atteint. */
const overflowing = () => {
  const page = document.querySelector('#app > div')
  const edge = page.getBoundingClientRect().right + 1
  const reachable = (e) => { for (let p = e.parentElement; p; p = p.parentElement) if (/(auto|scroll|hidden|clip)/.test(getComputedStyle(p).overflowX) && p.getBoundingClientRect().right <= edge && !p.matches('main, .page')) return true; return false }
  const out = [...page.querySelectorAll('*')].filter((e) => { const r = e.getBoundingClientRect(); return r.width && r.height && (r.right > edge || r.left < -1) && !reachable(e) })
  const sideways = [...page.querySelectorAll('main, .page')].filter((e) => e.scrollWidth > e.clientWidth + 1)
  return [...out, ...sideways].slice(0, 3).map((e) => `${e.tagName.toLowerCase()}.${e.className?.baseVal ?? e.className} « ${(e.textContent ?? '').trim().slice(0, 40)} »`)
}

const { chromium } = playwright()
globalThis.window ??= {} // `api.ts` cherche Tauri dès qu'il est lu
const server = await createServer({ root: join(root, 'ui'), configFile: join(root, 'vite.config.ts'), logLevel: 'error', server: { port, strictPort: true, watch: null, forwardConsole: false } })
await server.listen()
const { groups, background } = await server.ssrLoadModule('/src/lib/modules.ts')
const { sample } = await server.ssrLoadModule('/src/api.ts')
const { FOLDED, widthOf } = await server.ssrLoadModule('/src/lib/shell.svelte.ts')
const browser = await chromium.launch()

/** Tous les modules actifs : c'est là qu'il y a le plus à montrer. */
function everything(change = () => {}) {
  const state = sample()
  Object.values(state.settings.panels).forEach((p) => { p.enabled = true })
  change(state)
  return state
}

async function open(label, how, { state = everything(), delay = 0, slow, width = widthOf(label), storage = {} } = {}) {
  const context = await browser.newContext({ viewport: { width, height: 900 }, permissions: ['clipboard-read', 'clipboard-write'], reducedMotion: 'reduce' })
  const page = await context.newPage()
  const errors = []
  // Un refus que l'écran ne dit pas au joueur n'est pas une panne : compté à part.
  page.on('pageerror', (e) => { const text = String(e?.message ?? e); if (text === REFUSAL) silent.add(label); else errors.push(text) })
  // Les icônes et cartes viennent d'Internet : leur absence n'est pas une erreur ici.
  page.on('console', (m) => { if (['error', 'warning'].includes(m.type()) && !/Failed to load resource/.test(m.text())) errors.push(m.text()) })
  await page.route((url) => url.hostname !== 'localhost', (route) => route.abort())
  if (slow) await page.route(slow, async (route) => { await new Promise((r) => setTimeout(r, 400)); await route.continue().catch(() => {}) })
  await page.addInitScript((s) => Object.entries(s).forEach(([k, v]) => localStorage.setItem(k, v)), storage)
  await page.addInitScript(engine, { label, replies: answers[how], state, delay, REFUSAL, needs })
  await page.goto(`http://localhost:${port}/`)
  await page.waitForFunction(() => window.__faux && window.__faux.calls.includes('get_state'))
  return { page, errors, close: () => context.close() }
}
/** Les onglets de la fenêtre : un module peut avoir les siens plus bas. */
const tabOf = (page, tab) => page.getByRole('tablist').first().getByRole('tab', { name: tab.name, exact: true })
const chosen = (page) => page.getByRole('tablist').first().locator('[aria-selected=true]').innerText()
const settle = (page) => page.waitForTimeout(120)
const text = (page) => page.locator('#app').innerText()
const shown = (page) => page.waitForFunction(() => document.querySelector('#app')?.innerText.trim().length > 0, null, { timeout: 8000 }).then(() => true, () => false)
const report = (errors, where) => check(!errors.length, where, `erreurs : ${[...new Set(errors)].slice(0, 3).join(' | ')}`)

/** Suite de clics toujours pareille. */
function dice(seed) { return (n) => { seed = (seed * 1103515245 + 12345) % 2147483648; return Math.floor((seed / 2147483648) * n) } }
async function monkey(page, count, seed) {
  const roll = dice(seed)
  for (let i = 0; i < count; i++) {
    const targets = page.locator('main :is(button, input, select, summary, textarea):visible:enabled, .page :is(button, input, select, textarea):visible:enabled')
    const n = await targets.count()
    if (!n) return
    const one = targets.nth(roll(n))
    const kind = await one.evaluate((e) => (e.matches('select') ? 'select' : e.matches('textarea, input:not([type=checkbox], [type=radio], [type=range])') ? 'text' : 'click')).catch(() => null)
    if (kind === 'text') await one.fill(['12', '', 'abc', '-5', '99999999999999999999', '1h30'][roll(6)], { timeout: 500 }).catch(() => {})
    else if (kind === 'click') await one.click({ timeout: 500 }).catch(() => {})
    if (roll(3) === 0) await page.keyboard.press(['Enter', 'Escape', 'Tab'][roll(3)])
    await page.waitForTimeout(10)
  }
}

const panes = groups.flatMap((g) => g.panes).filter((p) => p.id !== 'hunt' && (!only || only === p.id || p.tabs?.some((t) => t.id === only)))
const started = Date.now()
if (images) mkdirSync(images, { recursive: true })

for (const pane of panes) {
  console.log(pane.name)
  const tabs = pane.tabs ?? [pane]
  for (const how of Object.keys(answers)) {
    const { page, errors, close } = await open(pane.id, how)
    for (const tab of tabs) {
      const where = `${pane.name} / ${tab.name}, ${how}`
      if (!(await shown(page))) { check(false, where, 'rien ne s\'affiche'); break }
      if (pane.tabs) await tabOf(page, tab).click()
      await settle(page)
      // Le premier affichage d'un onglet attend le chargement de son module.
      for (let n = 0; pane.tabs && n < 30 && (await tabOf(page, tab).getAttribute('aria-selected')) !== 'true'; n++) await page.waitForTimeout(100)
      if (pane.tabs) check((await tabOf(page, tab).getAttribute('aria-selected')) === 'true', where, 'onglet pas choisi')
      // Sans réponse du moteur, il suffit que la fenêtre tienne et se laisse fermer.
      const answered = how !== 'muet' && how !== 'refus'
      check(!answered || (await page.locator('main').innerText()).trim().length > 10, where, 'contenu vide')
      const out = await page.evaluate(overflowing)
      if (how === 'demo') { const more = await page.evaluate(scrolled); check(more <= 1, where, `${more} points à faire défiler dès l'ouverture`) }
      check(!out.length, where, `dépasse : ${out.join(', ')}`)
      check(!/undefined|NaN|\[object|null\b/.test(await text(page)), where, `texte brut : ${(await text(page)).match(/.{0,30}(undefined|NaN|\[object|null\b).{0,20}/)?.[0]}`)
      if (images) await page.screenshot({ path: join(images, `${pane.id}-${tab.id}-${how}.png`) })
      report(errors.splice(0), where)
      // Le moteur prévient sans arrêt, avec ou sans rapport avec cette fenêtre.
      await page.evaluate(() => { for (let i = 0; i < 15; i++) { window.__faux.emit('workshop', null); window.__faux.emit('seen', 18424); window.__faux.emit('target', null) } window.__faux.emit('state', structuredClone(window.__faux.state)) })
      await settle(page)
      check(!answered || (await text(page)).trim().length > 10, where, 'vide après des annonces du moteur')
      report(errors.splice(0), `${where}, annonces`)
      if (how === 'refus') {
        await page.locator('.pin').first().click()
        await settle(page)
        check((await text(page)).includes(REFUSAL), where, "un clic refusé ne dit rien")
      }
      if (how === 'demo' || how === 'refus') {
        await monkey(page, 30, 7)
        await settle(page)
        check((await page.locator('#app').count()) === 1 && (await text(page)).trim().length > 5, `${where}, clics`, 'plus rien à l\'écran')
        report(errors.splice(0), `${where}, clics`)
        if (tab !== tabs.at(-1)) { await page.reload(); await shown(page) }
      }
    }
    await close()
  }

  // Repliée puis dépliée : la largeur suit, et ce qui était en cours reste.
  {
    const where = `${pane.name}, repli`
    const { page, errors, close } = await open(pane.id, 'demo')
    await shown(page)
    await settle(page)
    const last = () => page.evaluate(() => window.__faux.widths.at(-1))
    check((await last()) === widthOf(pane.id), where, `largeur ${await last()} au départ`)
    for (let i = 0; i < 6; i++) await page.locator('.spine button').first().click()
    await page.locator('.spine button').first().click()
    await settle(page)
    check((await last()) === FOLDED && !(await page.locator('main').isVisible()), where, `largeur ${await last()} une fois repliée`)
    await page.evaluate(() => window.__faux.emit('state', { ...window.__faux.state, alarms: ['Enclos'] }))
    await settle(page)
    check(await page.getByRole('alert').first().isVisible(), where, 'une alarme reste cachée')
    await page.evaluate(() => window.__faux.emit('state', window.__faux.state))
    await page.locator('.spine button').first().click()
    await settle(page)
    check((await last()) === widthOf(pane.id) && (await page.locator('main').isVisible()), where, 'pas dépliée')
    report(errors, where)
    await close()
  }

  // Un état annoncé pendant que la première réponse arrive : le plus récent gagne.
  {
    const where = `${pane.name}, ordre des états`
    const { page, errors, close } = await open(pane.id, 'demo', { delay: 250 })
    await page.evaluate(() => window.__faux.emit('state', { ...window.__faux.state, alarms: ['Enclos'] }))
    await page.waitForTimeout(500)
    check((await text(page)).includes('Enclos'), where, "la réponse partie avant efface l'annonce arrivée après")
    report(errors, where)
    await close()
  }

  if (pane.tabs) {
    // Clics plus rapides que le chargement : le dernier onglet demandé est montré.
    for (const slow of pane.tabs) {
      const where = `${pane.name}, onglets vite, ${slow.name} lent`
      const file = new RegExp(`/${slow.id}Module\\.svelte(\\?.*)?$`, 'i')
      const first = pane.tabs.find((t) => t !== slow)
      const { page, errors, close } = await open(pane.id, 'demo', { slow: file, storage: { [`onglet-${pane.id}`]: first.id } })
      await shown(page)
      const press = (t) => tabOf(page, t).click()
      for (let i = 0; i < 4; i++) for (const t of pane.tabs) await press(t)
      await press(slow)
      const final = pane.tabs.find((t) => t !== slow && t !== first) ?? first
      await press(final)
      await page.waitForTimeout(900)
      check((await chosen(page)) === final.name, where, `montre ${await chosen(page)} au lieu de ${final.name}`)
      report(errors, where)
      await close()
    }
    // Demandé par une autre fenêtre alors que celle-ci est repliée.
    const last = pane.tabs.at(-1)
    const { page, errors, close } = await open(pane.id, 'demo', { storage: { [`replie-${pane.id}`]: '1' } })
    await page.waitForSelector('.spine')
    await page.evaluate((id) => { window.__faux.tab = id; window.__faux.emit('target', null) }, last.id)
    await page.waitForTimeout(400)
    check((await page.locator('main').isVisible()) && (await chosen(page)) === last.name, `${pane.name}, appel`, 'onglet demandé pas montré')
    report(errors, `${pane.name}, appel`)
    await close()
  }
}

if (!only || only === 'launcher') {
  console.log('Fenêtre principale')
  const states = {
    'premier lancement': (s) => Object.values(s.settings.panels).forEach((p) => { p.enabled = false }),
    'tout actif': () => {},
    'choix des fenêtres': (s) => Object.assign(s, { choosing: true, candidates: [{ id: 9, title: `${LONG} - Dofus`, name: LONG, process: 'Dofus.exe', suggested: true }] }),
    'sans personnage': (s) => { s.accounts = [] },
    'tout à la fois': (s) => Object.assign(s, { needsAdmin: true, repeat: true, warning: `${LONG} ${LONG}`, alarms: ['Enclos', LONG], whatsNew: `- ${LONG}\n- Deux`, newerGame: '3.9', update: { status: 'ready', version: '9.9.9', failedBefore: true } }),
  }
  for (const [name, change] of Object.entries(states)) {
    for (const how of Object.keys(answers)) {
      const where = `Fenêtre principale, ${name}, ${how}`
      const { page, errors, close } = await open('launcher', how, { state: everything(change), width: 48 + 344 })
      await page.waitForSelector('.rail')
      for (const drawer of name === 'choix des fenêtres' ? [null] : ['Mes modules', 'Que faire maintenant', 'Réglages']) {
        if (drawer) await page.getByRole('button', { name: drawer, exact: true }).click()
        await settle(page)
        for (const b of drawer === 'Réglages' ? background : []) {
          await page.getByRole('button', { name: `Détails : ${b.name}` }).click()
          await settle(page)
          // Le premier affichage attend le chargement du module.
          for (let n = 0; n < 30 && (await page.locator('.details').innerText()).trim().length <= 10; n++) await page.waitForTimeout(100)
          check((await page.locator('.details').innerText()).trim().length > 10, `${where}, ${b.name}`, 'détails vides')
        }
        const out = await page.evaluate(overflowing)
        check(!out.length, `${where}, ${drawer}`, `dépasse : ${out.join(', ')}`)
        check((await page.locator('.page').innerText()).trim().length > 10, `${where}, ${drawer}`, 'tiroir vide')
        check(!/undefined|NaN|\[object|null\b/.test(await text(page)), `${where}, ${drawer}`, 'texte brut')
        if (images) await page.screenshot({ path: join(images, `principale-${name}-${drawer}-${how}.png`.replaceAll(' ', '-')) })
        report(errors.splice(0), `${where}, ${drawer}`)
        await monkey(page, 25, 3)
        report(errors.splice(0), `${where}, ${drawer}, clics`)
        await page.reload()
        await page.waitForSelector('.rail')
      }
      await close()
    }
  }

  // Accueil d'un nouveau joueur, jusqu'au bout puis passé.
  for (const how of Object.keys(answers)) {
    const { page, errors, close } = await open('launcher', how, { state: everything((s) => { for (const [id, p] of Object.entries(s.settings.panels)) p.enabled = ['windows', 'screen'].includes(id); s.choosing = true }), width: 48 + 344 })
    const where = `Accueil, ${how}`
    await page.getByRole('button', { name: 'Continuer' }).click()
    await settle(page)
    if (how === 'refus') check((await text(page)).includes(REFUSAL), where, 'un refus ne dit rien')
    else {
      await page.getByRole('button', { name: 'Non merci' }).click()
      const out = await page.evaluate(overflowing)
      check(!out.length, where, `dépasse : ${out.join(', ')}`)
      await page.getByRole('button', { name: "C'est parti" }).click()
      await settle(page)
      check(await page.getByText('Quelles fenêtres sont tes personnages ?').isVisible(), where, 'le choix des fenêtres ne suit pas')
    }
    report(errors, where)
    await close()
  }

  console.log('Recherche flottante')
  for (const how of Object.keys(answers)) {
    const { page, errors, close } = await open('palette', how, { width: 640 })
    const where = `Recherche flottante, ${how}`
    const closed = () => page.evaluate(() => window.__faux.calls.filter((c) => c === 'close_palette').length)
    await page.getByRole('searchbox').waitFor()
    await page.evaluate(() => window.__faux.emit('opened'))
    for (const words of ['astrub', 'bouftou', 'ouro']) {
      await page.getByRole('searchbox').fill(words)
      await settle(page)
      check(!/invalid args|undefined|NaN/.test(await text(page)), where, `« ${words} » : ${(await text(page)).slice(0, 80)}`)
    }
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Enter')
    await settle(page)
    const before = await closed()
    await page.getByRole('searchbox').focus()
    await page.keyboard.press('Escape')
    await settle(page)
    check((await closed()) === before + 1, where, 'Échap ne referme pas une fois exactement')
    // Un minuteur se lance d'ici, puis la recherche rend la main au jeu.
    const other = await closed()
    await page.getByRole('searchbox').fill('minuteur 10')
    await page.keyboard.press('Enter')
    await settle(page)
    if (how === 'refus') check((await text(page)).includes(REFUSAL) && (await closed()) === other, where, 'un minuteur refusé ne dit rien')
    else check((await closed()) === other + 1 && (await page.evaluate(() => window.__faux.calls.includes('tell'))), where, 'un minuteur lancé ne rend pas la main')
    report(errors, where)
    await close()
  }

  console.log('Petite fenêtre')
  const { page, errors, close } = await open('overlay', 'demo', { width: 420 })
  await page.waitForFunction(() => window.__faux.listening('glance') && window.__faux.listening('copied'))
  const say = (event, payload) => page.evaluate(([e, p]) => window.__faux.emit(e, p), [event, payload])
  const glance = { id: 1, name: LONG, craftable: true, craft: 5, craftEstimated: true, missing: 0, market: null, marketAt: null, average: null, old: true }
  for (const copied of [...more.copy_status, { ...more.copy_status[0], advice: 'noOffer', lowest: null }, { ...more.copy_status[0], advice: 'unread' }, { ...more.copy_status[0], advice: { low: 4999 } }, { ...more.copy_status[0], advice: null, lot: null, unknown: true }, { ...more.copy_status[0], name: LONG }]) {
    for (const [event, payload] of [['glance', glance], ['copied', copied], ['glance', null], ['copied', null], ['copied', copied], ['glance', glance]]) await say(event, payload)
    await settle(page)
    const seen = await text(page)
    const given = copied.advice?.put ?? copied.advice?.low
    check(given ? seen.replace(/\s/g, '').startsWith(String(given)) && (await page.locator('.notice.ok, .notice.doubt').count()) === 1 : (await page.locator('.notice.no').count()) === 1, 'Petite fenêtre', `${JSON.stringify(copied.advice)} affiche « ${seen} »`)
    check(!/undefined|NaN|null/.test(seen), 'Petite fenêtre', `texte brut : ${seen}`)
    await say('copied', null)
    await settle(page)
    check(/Craft[\s\S]*Prix pas encore vu/.test(await text(page)), 'Petite fenêtre', 'le survol ne revient pas')
  }
  report(errors, 'Petite fenêtre')
  await close()
}

await browser.close()
await server.close()
if (silent.size) console.log(`Refus du moteur sans message à l'écran : ${[...silent].join(', ')}`)
console.log(`${checks} contrôles, ${problems.length} problème(s), ${Math.round((Date.now() - started) / 1000)} s`)
process.exit(problems.length ? 1 : 0)
