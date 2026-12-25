// Serveur de ModuloFus : prix de l'HDV partagés entre joueurs, et téléchargement des mises à jour.
// Il ne garde ni adresse IP, ni pseudo, ni kamas : seulement un numéro anonyme par installation.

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
const REPO = 'nemsproxi/modulofus'
const ISSUER = 'https://token.actions.githubusercontent.com'
const AUDIENCE = 'modulofus'

const now = () => Math.floor(Date.now() / 1000)
const reply = (body, status = 200, headers = {}) => Response.json(body, { status, headers: { 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', ...headers } })
const refuse = (status, error) => reply({ error }, status)
const whole = (n, low, high) => Number.isSafeInteger(n) && n >= low && n <= high
const version = (text) => (/^\d{1,4}\.\d{1,4}\.\d{1,4}$/.test(text ?? '') ? text.split('.').map(Number) : null)
const newer = (a, b) => { for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] > b[i]; return false }

async function sendPrices(request, env) {
  // L'adresse ne sert qu'à compter les envois de la minute : elle n'est ni écrite ni gardée.
  const { success } = await env.LIMIT.limit({ key: request.headers.get('cf-connecting-ip') ?? 'inconnu' })
  if (!success) return refuse(429, 'trop d’envois')
  if (Number(request.headers.get('content-length') ?? MOST_BODY + 1) > MOST_BODY) return refuse(413, 'envoi trop gros')
  const body = await request.json().catch(() => null)
  const { world, sender, prices } = body ?? {}
  if (!WORLDS.includes(world) || !/^[0-9a-f]{32}$/.test(sender ?? '') || !Array.isArray(prices) || !prices.length || prices.length > MOST_SENT) return refuse(400, 'envoi illisible')
  const time = now()
  const rows = []
  for (const line of prices) {
    const [item, lot, price, at] = Array.isArray(line) ? line : []
    if (!whole(item, 1, 1_000_000) || !LOTS.includes(lot) || !whole(price, 1, MAX_PRICE) || !whole(at, 1, time + 300)) return refuse(400, 'prix illisible')
    if (at > time - DAY) rows.push([item, lot, price, Math.min(at, time)])
  }
  if (!rows.length) return reply({ kept: 0 })
  // Rendu public, le numéro d'envoi permettrait d'écrire à la place d'un autre : seule son empreinte est gardée.
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(sender))
  const who = [...new Uint8Array(digest)].slice(0, 6).map((b) => b.toString(16).padStart(2, '0')).join('')
  const put = env.DB.prepare(`INSERT INTO prices (world, item, lot, sender, price, received, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
    ON CONFLICT DO UPDATE SET price = excluded.price, received = excluded.received, at = excluded.at WHERE excluded.at > prices.at`)
  await env.DB.batch(rows.map(([item, lot, price, at]) => put.bind(world, item, lot, who, price, time, at)))
  return reply({ kept: rows.length })
}

async function readPrices(url, env) {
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
      && claims.repository?.toLowerCase() === REPO && claims.ref === 'refs/heads/main'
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

async function download(name, env) {
  const file = await env.FILES.get(`file:${name}`, { type: 'stream', cacheTtl: 3600 })
  if (!file) return refuse(404, 'version introuvable')
  return new Response(file, { headers: {
    'content-type': 'application/octet-stream', 'content-disposition': `attachment; filename="ModuloFus_${name}_x64-setup.exe"`,
    'cache-control': 'public, max-age=86400, immutable', 'x-content-type-options': 'nosniff',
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
      if (route === 'GET /v1/prices') return await readPrices(url, env)
      if (route === 'GET /v1/version') return await latest(env)
      if (route === 'PUT /v1/version') return await publish(request, url, env, githubKeys)
      const file = /^GET \/dl\/(\d+\.\d+\.\d+)$/.exec(route)
      if (file) return await download(file[1], env)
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
