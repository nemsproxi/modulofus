// Serveur de ModuloFus : prix de l'HDV partagés entre joueurs, et téléchargement des mises à jour.
// Il ne garde ni adresse IP, ni pseudo, ni kamas. Chaque prix porte une empreinte qui change chaque jour et d'un serveur de
// jeu à l'autre : elle sert à compter les joueurs, pas à les suivre.

const LOTS = [1, 10, 100, 1000]
/** Serveurs de Dofus 3. */
const WORLDS = [50, 290, 291, 292, 293, 294, 295, 350, 351, 352, 353, 354, 355, 501, 502, 800]
const MOST_SENT = 100
const MOST_READ = 2000
const MOST_BODY = 20_000
const DAY = 86_400
/** Un prix plus vieux n'est plus rendu, puis effacé. */
const KEPT = 2 * DAY
const MAX_PRICE = 100_000_000_000
const MAX_INSTALLER = 24 * 1024 * 1024
const VERSIONS_KEPT = 3
/** Les heures sont arrondies : la seconde exacte n'apprend rien d'utile sur un prix. */
const GRAIN = 300
const REPO = 'nemsproxi/modulofus'
const REPO_ID = '1511697073'
const ISSUER = 'https://token.actions.githubusercontent.com'
const AUDIENCE = 'modulofus'

const now = () => Math.floor(Date.now() / 1000)
const reply = (body, status = 200, headers = {}) => Response.json(body, { status, headers: { 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', ...headers } })
const refuse = (status, error) => reply({ error }, status)
const whole = (n, low, high) => Number.isSafeInteger(n) && n >= low && n <= high
const version = (text) => (/^\d{1,4}\.\d{1,4}\.\d{1,4}$/.test(text ?? '') ? text.split('.').map(Number) : null)
const newer = (a, b) => { for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] > b[i]; return false }

/** L'adresse ne sert qu'à freiner les abus et à calculer l'empreinte du jour : elle n'est ni écrite ni gardée. */
const address = (request) => request.headers.get('cf-connecting-ip') ?? 'inconnu'
const free = async (kind, request, env) => (await env.LIMIT.limit({ key: `${kind}|${address(request)}` })).success

/** Une voix par adresse, par jour et par serveur de jeu : inventer des joueurs ne sert à rien. */
async function voice(request, world, time, env) {
  if (!env.SALT) throw new Error('SALT manque')
  const text = [env.SALT, Math.floor(time / DAY), world, address(request)].join('|')
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))
  return [...new Uint8Array(digest)].slice(0, 6).map((b) => b.toString(16).padStart(2, '0')).join('')
}

async function sendPrices(request, env) {
  if (!(await free('envoi', request, env))) return refuse(429, 'trop d’envois')
  // Pas une vraie protection : elle écarte seulement ce qui n'est pas l'appli.
  if (request.headers.get('user-agent') !== 'ModuloFus') return refuse(403, 'réservé à ModuloFus')
  // Une page web ne peut pas envoyer ce type depuis le navigateur d'un visiteur.
  if (!request.headers.get('content-type')?.startsWith('application/json')) return refuse(415, 'JSON attendu')
  if (Number(request.headers.get('content-length') ?? MOST_BODY + 1) > MOST_BODY) return refuse(413, 'envoi trop gros')
  const body = await request.json().catch(() => null)
  const { world, prices } = body ?? {}
  if (!WORLDS.includes(world) || !Array.isArray(prices) || !prices.length || prices.length > MOST_SENT) return refuse(400, 'envoi illisible')
  const time = now()
  const rows = []
  for (const line of prices) {
    const [item, lot, price, at] = Array.isArray(line) ? line : []
    if (!whole(item, 1, 1_000_000) || !LOTS.includes(lot) || !whole(price, 1, MAX_PRICE) || !whole(at, 1, 1e11)) return refuse(400, 'prix illisible')
    // Un PC à l'heure fausse ne bloque pas les autres prix de l'envoi.
    if (at > time - DAY && at <= time + GRAIN) rows.push([item, lot, price, Math.floor(Math.min(at, time) / GRAIN) * GRAIN])
  }
  const who = await voice(request, world, time, env)
  if (rows.length) {
    const put = env.DB.prepare(`INSERT INTO prices (world, item, lot, sender, price, received, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
      ON CONFLICT DO UPDATE SET price = excluded.price, received = excluded.received, at = excluded.at WHERE excluded.at >= prices.at`)
    await env.DB.batch(rows.map(([item, lot, price, at]) => put.bind(world, item, lot, who, price, time, at)))
  }
  // Rendue à l'appli pour qu'elle reconnaisse ses propres prix.
  return reply({ kept: rows.length, who })
}

async function readPrices(request, url, env) {
  if (!(await free('lecture', request, env))) return refuse(429, 'trop de lectures')
  const world = Number(url.searchParams.get('world'))
  const since = Number(url.searchParams.get('since') ?? 0)
  if (!WORLDS.includes(world) || !whole(since, 0, 1e11)) return refuse(400, 'demande illisible')
  const from = Math.max(since, now() - KEPT)
  const { results } = await env.DB.prepare('SELECT item, lot, sender, price, received, at FROM prices WHERE world = ?1 AND received >= ?2 ORDER BY received LIMIT ?3')
    .bind(world, from, MOST_READ + 1).all()
  let list = results
  let more = false
  if (list.length > MOST_READ) {
    // La dernière seconde peut être coupée : elle est laissée à la lecture suivante, sauf si elle remplit tout.
    const last = list[MOST_READ].received
    const full = list.filter((r) => r.received < last)
    more = true
    list = full.length ? full : list.slice(0, MOST_READ)
  }
  // Dix secondes sont relues : un envoi reçu juste avant peut finir de s’écrire juste après.
  const next = more ? Math.max(list.at(-1).received + 1, from) : Math.max(from, now() - 10)
  return reply({ next, more, prices: list.map((r) => [r.item, r.lot, r.price, r.at, r.sender]) })
}

const bytes = (text) => Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0))
const decode = (text) => JSON.parse(new TextDecoder().decode(bytes(text)))

/** Vérifie que la demande vient de la publication de ce dépôt, d'après la signature que GitHub donne à chaque fabrication. */
async function fromRelease(token, keys, time = now()) {
  try {
    const [head, body, signature] = token.split('.')
    const { alg, kid } = decode(head)
    const jwk = keys.find((k) => k.kid === kid)
    if (alg !== 'RS256' || !jwk) return false
    const key = await crypto.subtle.importKey('jwk', { kty: jwk.kty, n: jwk.n, e: jwk.e }, { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' }, false, ['verify'])
    if (!(await crypto.subtle.verify('RSASSA-PKCS1-v1_5', key, bytes(signature), new TextEncoder().encode(`${head}.${body}`)))) return false
    const claims = decode(body)
    return claims.iss === ISSUER && claims.aud === AUDIENCE && claims.exp > time && (claims.nbf ?? 0) <= time + 60
      && claims.repository?.toLowerCase() === REPO && claims.repository_id === REPO_ID && claims.ref === 'refs/heads/main'
      && claims.job_workflow_ref?.toLowerCase() === `${REPO}/.github/workflows/release.yml@refs/heads/main`
  } catch {
    return false
  }
}

async function publish(request, url, env, keys) {
  const token = request.headers.get('authorization')?.replace(/^Bearer /, '') ?? ''
  if (!(await fromRelease(token, await keys()))) return refuse(403, 'interdit')
  const [name, sha256] = [url.searchParams.get('version'), url.searchParams.get('sha256')]
  const size = Number(request.headers.get('content-length') ?? 0)
  if (!version(name) || !/^[0-9a-f]{64}$/.test(sha256 ?? '') || !whole(size, 1, MAX_INSTALLER)) return refuse(400, 'version illisible')
  const known = (await env.FILES.get('versions', 'json')) ?? []
  if (known.some((v) => v.version === name)) return refuse(409, 'version déjà publiée')
  if (known.length && !newer(version(name), version(known[0].version))) return refuse(409, 'version plus ancienne')
  const notes = decodeURIComponent(request.headers.get('x-notes') ?? '').slice(0, 5000)
  await env.FILES.put(`file:${name}`, request.body)
  // Écrite après le fichier : une version annoncée est toujours téléchargeable.
  const list = [{ version: name, sha256, size, notes, at: now() }, ...known]
  await env.FILES.put('versions', JSON.stringify(list.slice(0, VERSIONS_KEPT)))
  await Promise.all(list.slice(VERSIONS_KEPT).map((v) => env.FILES.delete(`file:${v.version}`)))
  return reply({ version: name })
}

async function latest(env) {
  const known = await env.FILES.get('versions', { type: 'json', cacheTtl: 30 })
  return known?.length ? reply(known[0]) : refuse(404, 'aucune version')
}

async function download(name, request, url, env) {
  if (!(await allowed(name, request, url, env))) return new Response(null, { status: 302, headers: { location: '/latest', 'cache-control': 'no-store' } })
  // Une version pas encore annoncée n'est pas cherchée : son absence resterait en mémoire une heure.
  const known = await env.FILES.get('versions', { type: 'json', cacheTtl: 30 })
  if (!known?.some((v) => v.version === name)) return refuse(404, 'version introuvable')
  const file = await env.FILES.get(`file:${name}`, { type: 'stream', cacheTtl: 3600 })
  if (!file) return refuse(404, 'version introuvable')
  return new Response(file, { headers: {
    'content-type': 'application/octet-stream', 'content-disposition': `attachment; filename="ModuloFus_${name}_x64-setup.exe"`,
    'cache-control': 'private, no-store', 'x-content-type-options': 'nosniff',
  } })
}

const escape = (text) => String(text).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`)

const hash = async (text) => new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)))
/** Même durée que la réponse soit bonne ou non. */
async function same(a, b) {
  const [x, y] = [await hash(a), await hash(b)]
  return x.reduce((odd, byte, i) => odd | (byte ^ y[i]), 0) === 0
}

/** Lien de téléchargement valable dix minutes, pour cette version seulement. */
async function sign(name, until, env) {
  const key = await crypto.subtle.importKey('raw', new TextEncoder().encode(env.SALT), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign'])
  const mark = await crypto.subtle.sign('HMAC', key, new TextEncoder().encode(`dl|${name}|${until}`))
  return [...new Uint8Array(mark)].map((b) => b.toString(16).padStart(2, '0')).join('')
}

/** Reçoit le mot de passe : ouvre le téléchargement, ou rend la page avec une explication. */
async function unlock(request, env) {
  if (!(await free('mot', request, env))) return page(env, 'Trop d’essais. Attends une minute.')
  if (Number(request.headers.get('content-length') ?? 1001) > 1000) return refuse(413, 'trop long')
  const word = (new URLSearchParams(await request.text()).get('mot') ?? '').trim()
  if (!env.PASSWORD || !word || !(await same(word, env.PASSWORD))) return page(env, 'Raté. Demande le mot de passe à la personne qui t’a envoyé ce lien.')
  const known = await env.FILES.get('versions', { type: 'json', cacheTtl: 30 })
  if (!known?.length) return page(env, '')
  const until = now() + 600
  return new Response(null, { status: 303, headers: { location: `/dl/${known[0].version}?jusqua=${until}&cle=${await sign(known[0].version, until, env)}`, 'cache-control': 'no-store', 'referrer-policy': 'no-referrer' } })
}

/** Un lien donné par `unlock`, ou une appli déjà installée qui se met à jour. */
async function allowed(name, request, url, env) {
  const until = Number(url.searchParams.get('jusqua'))
  if (whole(until, now(), now() + 600) && (await same(url.searchParams.get('cle') ?? '', await sign(name, until, env)))) return true
  return request.headers.get('user-agent') === 'ModuloFus'
}

/** Page à envoyer aux copains : toujours la dernière version, contre le mot de passe. */
async function page(env, answer) {
  const known = (await env.FILES.get('versions', { type: 'json', cacheTtl: 30 })) ?? []
  const last = known[0]
  const news = last ? last.notes.split('\n').map((l) => l.replace(/^\s*-\s*/, '').trim()).filter(Boolean) : []
  const html = `<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>ModuloFus</title><meta name="description" content="Boîte à outils Windows pour Dofus 3"><meta name="robots" content="noindex">
<style>
:root{color-scheme:dark}*{box-sizing:border-box}
body{margin:0;min-height:100vh;display:grid;place-items:center;padding:32px 20px;background:#141a16;color:#e9eee6;font:16px/1.55 system-ui,"Segoe UI",sans-serif}
main{width:100%;max-width:520px}h1{margin:0;font-size:34px;letter-spacing:-.02em}h2{margin:32px 0 6px;font-size:16px}p{margin:6px 0}
.mut,li{color:#a7b3a5}ul,ol{margin:0;padding-left:20px}li{margin:4px 0}
.ask{margin:24px 0 10px;padding:18px 20px 20px;border-radius:8px;background:#c1e02b;color:#141a16;animation:in .25s ease-out}
.ask label{display:block;margin-bottom:10px;font-size:19px;font-weight:700}.ask div{display:flex;gap:8px;flex-wrap:wrap}
input,button{font:inherit;border:0;border-radius:6px;padding:11px 14px}input{flex:1;min-width:160px;background:#f7fae9;color:#141a16}
button{background:#141a16;color:#e9eee6;font-weight:650;cursor:pointer;transition:transform .15s}button:active{transform:scale(.97)}
:focus-visible{outline:3px solid #141a16;outline-offset:2px}.ask p{margin:12px 0 0;font-weight:600}.no{animation:no .35s}
@keyframes in{from{opacity:0;transform:translateY(6px)}}@keyframes no{20%,60%{transform:translateX(-6px)}40%,80%{transform:translateX(6px)}}
@media(prefers-reduced-motion:reduce){*{animation:none!important;transition:none!important}}
</style></head><body><main>
<h1>ModuloFus</h1><p class="mut">Boîte à outils Windows pour Dofus 3 : prix, craft, récolte, donjons, quêtes, multicompte.</p>
${last ? `<form class="ask${answer ? ' no' : ''}" action="/latest" method="post"><label for="mot">Quel est le mot magique ?</label><div><input id="mot" name="mot" type="password" autocomplete="off" autofocus required maxlength="100"><button>Télécharger</button></div>${answer ? `<p role="alert">${escape(answer)}</p>` : ''}</form><p class="mut">Version ${escape(last.version)}, Windows 10 ou 11, ${(last.size / 1048576).toFixed(1).replace('.', ',')} Mo. Les mises à jour se font ensuite toutes seules.</p>` : '<p>Aucune version pour l’instant.</p>'}
<h2>À l’installation</h2><ol><li>Windows affiche « Windows a protégé votre ordinateur » : l’appli n’est pas signée.</li><li>Clique sur « Informations complémentaires », puis « Exécuter quand même ».</li></ol>
${news.length ? `<h2>Nouveautés</h2><ul>${news.map((n) => `<li>${escape(n)}</li>`).join('')}</ul>` : ''}
<h2>À savoir</h2><p class="mut">ModuloFus n’est pas lié à Ankama. L’écoute réseau, le clic partout et les prix de vente automatiques peuvent être vus comme des infractions et faire bannir un compte. À toi de choisir ce que tu actives.</p>
</main></body></html>`
  return new Response(html, { headers: {
    'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer',
    'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
  } })
}

async function githubKeys() {
  const response = await fetch(`${ISSUER}/.well-known/jwks`)
  if (!response.ok) throw new Error(`clés de GitHub : ${response.status}`)
  return (await response.json()).keys
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url)
    const route = `${request.method} ${url.pathname}`
    try {
      if (route === 'POST /v1/prices') return await sendPrices(request, env)
      if (route === 'GET /v1/prices') return await readPrices(request, url, env)
      if (route === 'GET /v1/version') return await latest(env)
      if (route === 'PUT /v1/version') return await publish(request, url, env, githubKeys)
      if (route === 'GET /' || route === 'GET /latest') return await page(env, '')
      if (route === 'POST /latest') return await unlock(request, env)
      const file = /^GET \/dl\/(\d+\.\d+\.\d+)$/.exec(route)
      if (file) return await download(file[1], request, url, env)
      return refuse(404, 'rien ici')
    } catch (error) {
      console.error(JSON.stringify({ route, error: String(error) }))
      return refuse(500, 'erreur du serveur')
    }
  },
  async scheduled(_event, env) {
    const { meta } = await env.DB.prepare('DELETE FROM prices WHERE received < ?1').bind(now() - KEPT).run()
    console.log(JSON.stringify({ effaces: meta.changes }))
  },
}
