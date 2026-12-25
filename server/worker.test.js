import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { after, before, test } from 'node:test'
import { convertV4MiniflareOptions, Miniflare, Response } from 'miniflare'

const read = (name) => readFileSync(new URL(name, import.meta.url), 'utf8')
const algorithm = { name: 'RSASSA-PKCS1-v1_5', modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: 'SHA-256' }
const [good, bad] = await Promise.all([0, 1].map(() => crypto.subtle.generateKey(algorithm, true, ['sign', 'verify'])))
const jwk = { ...(await crypto.subtle.exportKey('jwk', good.publicKey)), kid: 'github' }
const b64 = (data) => Buffer.from(typeof data === 'string' ? data : new Uint8Array(data)).toString('base64url')
const second = () => Math.floor(Date.now() / 1000)
async function token(changes = {}, pair = good, head = { alg: 'RS256', kid: 'github' }) {
  const claims = { iss: 'https://token.actions.githubusercontent.com', aud: 'modulofus', exp: second() + 300, repository: 'Nemsproxi/modulofus', repository_id: '1511697073', ref: 'refs/heads/main', job_workflow_ref: 'Nemsproxi/modulofus/.github/workflows/release.yml@refs/heads/main', ...changes }
  const text = `${b64(JSON.stringify(head))}.${b64(JSON.stringify(claims))}`
  return `${text}.${b64(await crypto.subtle.sign('RSASSA-PKCS1-v1_5', pair.privateKey, new TextEncoder().encode(text)))}`
}

let mf
before(async () => {
  mf = new Miniflare(convertV4MiniflareOptions({
    modules: true, script: read('worker.js'), compatibilityDate: '2026-12-01', d1Databases: ['DB'], kvNamespaces: ['FILES'], bindings: { SALT: 'sel', PASSWORD: 'Essai+1é' },
    ratelimits: { LIMIT: { namespace_id: '1', simple: { limit: 20, period: 60 } } },
    outboundService: () => Response.json({ keys: [jwk] }),
  }))
  const db = await mf.getD1Database('DB')
  for (const part of read('schema.sql').replace(/--.*$/gm, '').split(';').filter((s) => s.trim())) await db.prepare(part).run()
})
after(() => mf.dispose())

let address = 0
const post = (body, ip = `10.0.0.${++address}`, type = 'application/json', agent = 'ModuloFus') => {
  const text = typeof body === 'string' ? body : JSON.stringify(body)
  return mf.dispatchFetch('http://x/v1/prices', { method: 'POST', body: text, headers: { 'cf-connecting-ip': ip, 'user-agent': agent, 'content-type': type, 'content-length': String(Buffer.byteLength(text)) } })
}
const prices = async (world, since = 0) => (await mf.dispatchFetch(`http://x/v1/prices?world=${world}&since=${since}`, { headers: { 'cf-connecting-ip': `10.1.0.${++address}` } })).json()
const [ann, bob] = ['1.1.1.1', '2.2.2.2']

test('un prix envoyé revient, une fois par joueur, sans rien qui le désigne', async () => {
  const at = second() - 1000
  const first = await (await post({ world: 291, prices: [[312, 100, 3454, at]] }, ann)).json()
  assert.equal(first.kept, 1)
  await post({ world: 291, prices: [[312, 100, 3300, at]] }, bob)
  await post({ world: 291, prices: [[312, 100, 3400, at + 400]] }, ann)
  // Plus ancien que celui déjà connu : ignoré.
  await post({ world: 291, prices: [[312, 100, 9999, at - 900]] }, ann)
  const got = await prices(291)
  assert.deepEqual(got.prices.map((p) => p[2]).sort(), [3300, 3400])
  assert.ok(got.prices.some((p) => p[4] === first.who) && got.prices.every((p) => /^[0-9a-f]{12}$/.test(p[4]) && p[3] % 300 === 0))
  assert.deepEqual((await prices(292)).prices, [], 'chaque serveur de jeu a ses prix')
  assert.notEqual((await (await post({ world: 292, prices: [[1, 1, 5, at]] }, ann)).json()).who, first.who, 'introuvable d’un serveur à l’autre')
  assert.ok(got.next <= second() && got.next > second() - 20)
})
test('inventer des joueurs depuis une même adresse ne donne qu’une voix', async () => {
  for (const sender of ['a', 'b', 'c']) await post({ world: 293, sender: sender.repeat(32), prices: [[7, 1, 4900, second()]] }, '6.6.6.6')
  assert.equal((await prices(293)).prices.length, 1)
})
test('les envois anormaux sont refusés', async () => {
  const at = second()
  const line = [312, 1, 68, at]
  for (const body of ['{', {}, { world: 1, prices: [line] }, { world: 291, prices: [] },
    { world: 291, prices: Array(101).fill(line) }, ...[[312, 5, 68, at], [312, 1, 0, at], [312, 1, -5, at], [312, 1, 1.5, at], [0, 1, 5, at], ['312', 1, 5, at], null, "1'; DROP TABLE prices"].map((l) => ({ world: 291, prices: [l] }))]) {
    assert.equal((await post(body)).status, 400, JSON.stringify(body).slice(0, 80))
  }
  assert.equal((await post('x'.repeat(30_000))).status, 413)
  assert.equal((await post({ world: 291, prices: [line] }, undefined, 'text/plain')).status, 415, 'une page web')
  assert.equal((await post({ world: 291, prices: [line] }, undefined, undefined, 'curl')).status, 403, 'pas l’appli')
  // Trop vieux, ou d'un PC à l'heure fausse : le reste de l'envoi compte.
  assert.equal((await (await post({ world: 291, prices: [[999, 1, 5, at - 90_000], [999, 1, 5, at + 9999], [998, 1, 5, at]] })).json()).kept, 1)
  assert.equal((await mf.dispatchFetch('http://x/v1/prices?world=291&since=abc')).status, 400)
})
test('une même adresse est freinée', async () => {
  const send = () => post({ world: 295, prices: [[1, 1, 5, second()]] }, '9.9.9.9')
  const codes = []
  for (let i = 0; i < 22; i++) codes.push((await send()).status)
  assert.deepEqual([codes[0], codes.at(-1)], [200, 429])
  const reads = []
  for (let i = 0; i < 22; i++) reads.push((await mf.dispatchFetch('http://x/v1/prices?world=295', { headers: { 'cf-connecting-ip': '9.9.9.9' } })).status)
  assert.deepEqual([reads[0], reads.at(-1)], [200, 429])
})
test('beaucoup de prix : lus par morceaux, sans perte', async () => {
  const db = await mf.getD1Database('DB')
  const put = db.prepare('INSERT INTO prices VALUES (350, ?1, 1, ?2, 10, ?3, ?3)')
  for (let part = 0; part < 5; part++) await db.batch(Array.from({ length: 1000 }, (_, i) => put.bind(part * 1000 + i + 1, 'x', second() - 5000 + part * 1000 + (i % 900))))
  const seen = new Set()
  let [since, turns, more] = [0, 0, true]
  while (more && turns++ < 10) { const got = await prices(350, since); got.prices.forEach((p) => seen.add(p[0])); [since, more] = [got.next, got.more] }
  assert.equal(seen.size, 5000)
  assert.ok(turns >= 3)
})
test('le ménage efface les prix de plus de deux jours', async () => {
  const db = await mf.getD1Database('DB')
  await db.prepare('INSERT INTO prices VALUES (501, 1, 1, ?1, 10, ?2, ?2)').bind('x', second() - 3 * 86_400).run()
  await (await mf.getWorker()).scheduled({ cron: '17 4 * * *' })
  assert.equal(await db.prepare('SELECT count(*) n FROM prices WHERE world = 501').first('n'), 0)
  assert.ok((await db.prepare('SELECT count(*) n FROM prices WHERE world = 291').first('n')) > 0)
})

const exe = Buffer.from('MZ installeur')
/** Comme l'appli installée qui se met à jour. */
const fetchApp = (path) => mf.dispatchFetch(`http://x${path}`, { headers: { 'user-agent': 'ModuloFus' }, redirect: 'manual' })
const publish = (name, bearer, sha = 'c'.repeat(64)) => mf.dispatchFetch(`http://x/v1/version?version=${name}&sha256=${sha}`, {
  method: 'PUT', body: exe, headers: { authorization: `Bearer ${bearer}`, 'content-length': String(exe.length), 'x-notes': encodeURIComponent('- Nouveauté « été »\n- Deux') } })

test('une version ne peut venir que de la publication du dépôt', async () => {
  assert.equal((await mf.dispatchFetch('http://x/v1/version')).status, 404)
  const refused = [
    '', 'a.b.c', await token({}, bad), await token({ repository: 'autre/modulofus' }), await token({ repository_id: '2' }), await token({ ref: 'refs/heads/essai' }),
    await token({ exp: second() - 1 }), await token({ aud: 'autre' }), await token({ iss: 'https://autre' }),
    await token({ job_workflow_ref: 'Nemsproxi/modulofus/.github/workflows/autre.yml@refs/heads/main' }),
    await token({}, good, { alg: 'none', kid: 'github' }), await token({}, good, { alg: 'RS256', kid: 'inconnu' }),
  ]
  for (const [i, t] of refused.entries()) assert.equal((await publish('0.1.20', t)).status, 403, `jeton ${i}`)
  assert.equal((await fetchApp('/dl/0.1.20')).status, 404)
})
test('publier, annoncer, télécharger, et garder trois versions', async () => {
  for (const name of ['0.1.20', '0.1.21', '0.1.22', '0.2.0']) assert.equal((await publish(name, await token())).status, 200, name)
  assert.equal((await publish('0.2.0', await token())).status, 409)
  assert.equal((await publish('0.1.99', await token())).status, 409, 'jamais de retour en arrière')
  assert.equal((await publish('0.3', await token())).status, 400)
  assert.equal((await publish('0.3.0', await token(), 'zz')).status, 400)
  const said = await (await mf.dispatchFetch('http://x/v1/version')).json()
  assert.deepEqual([said.version, said.size, said.notes], ['0.2.0', exe.length, '- Nouveauté « été »\n- Deux'])
  const file = await fetchApp('/dl/0.2.0')
  assert.equal(file.headers.get('content-disposition'), 'attachment; filename="ModuloFus_0.2.0_x64-setup.exe"')
  assert.ok(Buffer.from(await file.arrayBuffer()).equals(exe))
  assert.deepEqual(await Promise.all(['0.1.20', '0.1.21'].map(async (v) => (await fetchApp(`/dl/${v}`)).status)), [404, 200])
})
let guest = 0
const say = (word, ip = `7.7.7.${++guest}`) => {
  const body = new URLSearchParams({ mot: word }).toString()
  return mf.dispatchFetch('http://x/latest', { method: 'POST', body, redirect: 'manual', headers: { 'cf-connecting-ip': ip, 'content-type': 'application/x-www-form-urlencoded', 'content-length': String(body.length) } })
}
const visit = (path) => mf.dispatchFetch(`http://x${path}`, { redirect: 'manual' })

test('sans mot de passe, personne ne télécharge, même avec l’adresse directe', async () => {
  const html = await (await visit('/latest')).text()
  assert.ok(html.includes('Version 0.2.0') && html.includes('Exécuter quand même') && html.includes('Nouveauté « été »'))
  assert.ok(!html.includes('/dl/') && !html.includes('role="alert"') && !html.includes('Essai'), 'aucun indice')
  for (const path of ['/dl/0.2.0', '/dl/0.2.0?jusqua=99999999999&cle=abc', `/dl/0.2.0?jusqua=${second() + 60}&cle=${'a'.repeat(64)}`]) {
    const no = await visit(path)
    assert.deepEqual([no.status, no.headers.get('location')], [302, '/latest'], path)
  }
  for (const word of ['donne', '', '<script>alert(1)</script>', 'essai+1é', 'Essai1é', 'Essai+1e', 'Essai 1é', 'Essai+1é!']) {
    const no = await say(word)
    const text = await no.text()
    assert.ok(no.status === 200 && text.includes('role="alert"') && !text.includes('<script'), word)
  }
})
test('avec le mot de passe, un lien qui ne sert que dix minutes et pour cette version', async () => {
  for (const word of ['Essai+1é', ' Essai+1é ']) {
    const yes = await say(word)
    assert.equal(yes.status, 303, word)
    const path = yes.headers.get('location')
    assert.match(path, /^\/dl\/0\.2\.0\?jusqua=\d+&cle=[0-9a-f]{64}$/)
    assert.ok(Buffer.from(await (await visit(path)).arrayBuffer()).equals(exe))
    assert.equal((await visit(path.replace('0.2.0', '0.1.22'))).status, 302, 'une autre version')
    assert.equal((await visit(path.replace(/jusqua=(\d+)/, (_, n) => `jusqua=${Number(n) - 1}`))).status, 302, 'une autre heure')
  }
})
test('les essais sont limités', async () => {
  let last
  for (let i = 0; i < 22; i++) last = await (await say('essai', '8.8.8.8')).text()
  assert.ok(last.includes('Trop d’essais'))
  assert.equal((await say('Essai+1é', '8.8.8.8')).status, 200, 'même le bon')
})
test('des nouveautés piégées restent du texte', async () => {
  const files = await mf.getKVNamespace('FILES')
  const known = JSON.parse(await files.get('versions'))
  await files.put('versions', JSON.stringify([{ ...known[0], notes: '- <script>alert(1)</script>' }, ...known.slice(1)]))
  const again = await visit('/')
  assert.ok(!(await again.text()).includes('<script'))
  assert.match(again.headers.get('content-security-policy'), /default-src 'none'/)
})
test('le reste répond 404', async () => {
  for (const path of ['/dl/../x', '/v1/autre']) assert.equal((await mf.dispatchFetch(`http://x${path}`)).status, 404)
})
