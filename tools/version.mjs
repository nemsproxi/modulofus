#!/usr/bin/env node
// Passe à une nouvelle version : `node tools/version.mjs 0.1.4`, après avoir rempli CHANGELOG.md.
// Ensuite : commit, puis `git tag v0.1.4 && git push origin v0.1.4`. GitHub fabrique et publie l'installeur.
import { readFileSync, writeFileSync } from 'node:fs'

const next = process.argv[2] ?? ''
const file = (name) => new URL(`../${name}`, import.meta.url)
const current = JSON.parse(readFileSync(file('package.json'), 'utf8')).version
const rank = (v) => v.split('.').reduce((n, part) => n * 1000 + Number(part), 0)

const fail = (text) => { console.error(text); process.exit(1) }
if (!/^\d{1,3}\.\d{1,3}\.\d{1,3}$/.test(next)) fail('Numéro attendu, par exemple 0.1.4')
if (rank(next) <= rank(current)) fail(`${next} doit être plus récent que ${current}`)
if (!readFileSync(file('CHANGELOG.md'), 'utf8').split(/\r?\n/).includes(`## ${next}`)) fail(`Ajoute « ## ${next} » et ses nouveautés dans CHANGELOG.md`)

const lock = JSON.parse(readFileSync(file('package-lock.json'), 'utf8'))
lock.version = lock.packages[''].version = next
writeFileSync(file('package-lock.json'), JSON.stringify(lock, null, 2) + '\n')
writeFileSync(file('package.json'), readFileSync(file('package.json'), 'utf8').replace(`"version": "${current}"`, `"version": "${next}"`))
console.log(`${current} → ${next}`)
