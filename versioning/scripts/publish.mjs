import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { repo, syncVersion, validateVersion } from './sync-version.mjs'

// Only run in the final job, on a fresh checkout of the original event SHA.
// The checkout includes all tags, including any created by a previous attempt.
export function pushRelease(root, version) {
  validateVersion(version)
  const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim()
  const tag = 'v' + version
  git('apply', '--index', 'dist/plan/release.patch')
  if (syncVersion(root) !== version) throw new Error('Release patch does not match the build')
  const tree = git('write-tree')
  if (git('tag', '--list', tag)) {
    if (git('cat-file', '-t', tag) !== 'tag' ||
        git('rev-parse', tag + '^') !== git('rev-parse', 'HEAD') ||
        git('rev-parse', tag + '^{tree}') !== tree) {
      throw new Error('Refusing to reuse a different release at ' + tag)
    }
    return // The commit and tag landed, but publication may need to resume.
  }

  git('commit', '-m', 'Release ' + version)
  git('tag', '-a', tag, '-m', 'Vijver ' + version)
  // A concurrent push to main rejects both refs. The next push replans all pending changes.
  git('push', '--atomic', 'origin', 'HEAD:refs/heads/main', 'refs/tags/' + tag)
}

export function assets(root, version) {
  const dist = join(root, 'dist')
  const base = 'vijver-' + version + '-windows-x64.'
  const files = []
  function verify(file, expected) {
    const actual = createHash('sha256').update(readFileSync(join(dist, file))).digest('hex')
    if (actual !== expected) throw new Error('Invalid checksum for ' + file)
  }
  for (const ext of ['zip', 'msi']) {
    const name = base + ext
    const checksum = name + '.sha256'
    const [hash, filename] = readFileSync(join(dist, checksum), 'utf8').trim().split(/\s+/)
    if (filename !== name) throw new Error('Mismatched checksum filename for ' + name)
    verify(name, hash)
    files.push(name, checksum)
  }
  for (const dir of readdirSync(join(root, 'widgets'))) {
    const manifest = join(root, 'widgets', dir, 'widget.json')
    let widget
    try { widget = JSON.parse(readFileSync(manifest, 'utf8')) }
    catch (error) {
      if (['ENOTDIR', 'ENOENT'].includes(error.code)) continue
      throw error
    }
    if (!/^[\w.-]+$/.test(widget.id)) throw new Error('Invalid widget id')
    const name = 'widgets/' + widget.id
    const metadata = JSON.parse(readFileSync(join(dist, name + '.json'), 'utf8'))
    if (widget.version !== metadata.version) throw new Error('Incorrect version for ' + name)
    verify(name + '.zip', metadata.sha256)
    files.push(name + '.zip', name + '.json')
  }
  return files.map(file => 'dist/' + file)
}

export function publish(version, files, gh) {
  validateVersion(version)
  const tag = 'v' + version
  // Listing includes drafts. A failed API request must never look like an absent release.
  const state = gh('api', '--paginate', 'repos/{owner}/{repo}/releases', '--jq',
    '.[] | select(.tag_name == "' + tag + '") | if .draft then "draft" else "published" end').trim()
  if (state === 'published') return
  if (state && state !== 'draft') throw new Error('Ambiguous release state for ' + tag)
  if (!state) {
    gh('release', 'create', tag, '--verify-tag', '--draft', '--title', 'Vijver ' + version,
      '--notes-file', 'dist/plan/notes.md')
  }
  gh('release', 'upload', tag, '--clobber', ...files)
  gh('release', 'edit', tag, '--draft=false')
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const version = process.argv[2]
  validateVersion(version)
  const files = assets(repo, version)
  pushRelease(repo, version)
  publish(version, files, (...args) => execFileSync('gh', args, { cwd: repo, encoding: 'utf8' }))
}
