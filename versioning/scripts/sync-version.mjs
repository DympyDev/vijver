import { readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export const repo = fileURLToPath(new URL('../../', import.meta.url))
const read = (root, path) => readFileSync(join(root, path), 'utf8')

export function validateVersion(version) {
  // Windows Installer compares three numeric fields, with a byte for each of the first two.
  if (!/^(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)$/.test(version) ||
      version.split('.').some((n, i) => Number(n) > [255, 255, 65535][i])) {
    throw new Error('Invalid stable MSI version ' + version)
  }
}

// Validate every input before updating any file. Never regenerate unrelated dependencies.
export function syncVersion(root, next) {
  const pkg = JSON.parse(read(root, 'versioning/package.json'))
  const lock = JSON.parse(read(root, 'versioning/package-lock.json'))
  const current = pkg.version
  validateVersion(current)
  if (next !== undefined) validateVersion(next)
  if (pkg.name !== 'vijver' || !pkg.private || lock.name !== pkg.name ||
      lock.version !== current || lock.packages[''].version !== current) {
    throw new Error('Expected the private vijver package and matching npm lockfile')
  }

  const files = new Map()
  function replace(path, pattern, suffix = '') {
    const source = read(root, path)
    const matches = [...source.matchAll(pattern)]
    if (matches.length !== 1 || matches[0][2] !== current + suffix) {
      throw new Error(path + ' must contain exactly one Vijver version matching ' + current)
    }
    files.set(path, source.replace(pattern, (_, prefix) => prefix + next + suffix))
  }
  replace('app/Cargo.toml', /(^\[package\]\r?\n(?:(?!\[|version = )[^\r\n]*\r?\n)*version = ")([^"]+)(?=")/gm)
  replace('app/Cargo.lock', /(^name = "vijver"\r?\nversion = ")([^"]+)(?=")/gm)
  replace('app/package/AppxManifest.xml', /(<Identity\b[^>]*\bName="Vijver"[^>]*\bVersion=")([^"]+)(?=")/g, '.0')

  if (next === undefined) return current
  pkg.version = lock.version = lock.packages[''].version = next
  for (const [file, json] of [['package.json', pkg], ['package-lock.json', lock]]) {
    files.set('versioning/' + file, JSON.stringify(json, null, 2) + '\n')
  }
  for (const [path, content] of files) writeFileSync(join(root, path), content)
  return [...files.keys()]
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv[2] !== '--check') throw new Error('Use npm run check to verify version sync')
  console.log('Vijver versions agree at ' + syncVersion(repo))
}
