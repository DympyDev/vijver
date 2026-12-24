import test from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { tmpdir } from 'node:os'
import { addChange } from '../scripts/changeset.mjs'
import { checkPullRequest, planRelease, prepare, shouldPublish } from '../scripts/release.mjs'
import { assets, publish, pushRelease } from '../scripts/publish.mjs'
import { repo, syncVersion, validateVersion } from '../scripts/sync-version.mjs'

const read = path => readFileSync(path, 'utf8')
function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'vijver release '))
  t.after(() => rmSync(root, { recursive: true, force: true, maxRetries: 3 }))
  const put = (file, value) => {
    const path = join(root, file)
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, value)
  }
  const get = file => read(join(root, file))
  const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8', stdio: 'pipe' }).trim()
  const commit = () => { git('add', '.'); git('commit', '-qm', 'Fixture') }
  put('.gitignore', 'dist/\n')
  put('versioning/.changeset/config.json', read(join(repo, 'versioning/.changeset/config.json')))
  put('versioning/package.json', '{"name":"vijver","private":true,"version":"0.13.0"}\n')
  put('versioning/package-lock.json', '{"name":"vijver","version":"0.13.0","packages":{"":{"version":"0.13.0"}}}\n')
  put('app/Cargo.toml', '[package]\nname = "vijver"\nversion = "0.13.0"\n[dependencies.windows]\nversion = "0.62"\n')
  put('app/Cargo.lock', '[[package]]\nname = "vijver"\nversion = "0.13.0"\n[[package]]\nname = "other"\nversion = "0.13.0"\n')
  put('app/package/AppxManifest.xml', '<Identity Name="Vijver" Version="0.13.0.0" />\n')
  put('CHANGELOG.md', '# Changelog\n\n## [0.13.0] - 2026-12-24\n\nPrevious notes.\n')
  put('.github/release-notes.md', '## Install\n\nSetup instructions.\n')
  git('init', '-q', '-b', 'main')
  git('config', 'user.name', 'Test')
  git('config', 'user.email', 'test@example.org')
  git('config', 'commit.gpgsign', 'false')
  git('config', 'tag.gpgsign', 'false')
  git('config', 'core.autocrlf', 'false')
  commit()
  return { root, put, get, git, commit }
}

test('no pending changes is a clean no-op, PRs require their own note only for product changes', async t => {
  const { root, git, put, commit } = fixture(t)
  const plan = await planRelease(root)
  assert.equal(plan.next, undefined)
  assert.equal(shouldPublish(plan, 'push', 'refs/heads/main'), false)
  const base = git('rev-parse', 'HEAD')
  put('app/README.md', 'Docs')
  put('app/scripts/release.ps1', 'Release tooling')
  put('app/scripts/test-identity.ps1', 'Tests')
  put('site/docs.md', 'Guide')
  commit()
  checkPullRequest(root, base, plan)
  put('app/src/main.rs', 'fn main() {}')
  commit()
  assert.throws(() => checkPullRequest(root, base, plan), /new changeset/)
  addChange(root, 'patch', 'Fixed', 'Restored startup.')
  commit()
  checkPullRequest(root, base, await planRelease(root))
})

test('Changesets picks the highest bump, preserves history and groups notes independently of bump', async t => {
  const { root, git, get, commit } = fixture(t)
  const old = get('CHANGELOG.md')
  addChange(root, 'patch', 'Changed', 'Adjusted sizing.')
  addChange(root, 'patch', 'Fixed', 'Fixed a crash.')
  assert.equal((await planRelease(root)).next, '0.13.1')
  addChange(root, 'minor', 'Added', 'Enabled **profiles**.')
  commit()
  const plan = await planRelease(root)
  assert.equal(git('status', '--porcelain'), '')
  assert.equal(plan.next, '0.14.0')
  assert.equal(plan.body, '### Added\n- Enabled **profiles**.\n\n### Changed\n- Adjusted sizing.\n\n### Fixed\n- Fixed a crash.')
  assert.equal(shouldPublish(plan, 'push', 'refs/heads/main'), true)
  assert.equal(shouldPublish(plan, 'push', 'refs/heads/work'), false)
  assert.equal(shouldPublish(plan, 'workflow_dispatch', 'refs/heads/main'), false)
  prepare(root, plan)
  assert.equal(syncVersion(root), '0.14.0')
  assert.match(get('app/Cargo.toml'), /version = "0.62"/)
  assert.match(get('app/Cargo.lock'), /"other"\nversion = "0.13.0"/)
  assert.match(get('app/package/AppxManifest.xml'), /Version="0.14.0.0"/)
  assert.match(get('CHANGELOG.md'), /^# Changelog\n\n## \[0\.14\.0\] - \d{4}-\d\d-\d\d\n/)
  assert.ok(get('CHANGELOG.md').endsWith(old.slice(old.indexOf('## ['))))
  assert.equal(get('dist/plan/notes.md'), plan.body + '\n\n' + get('.github/release-notes.md'))
  assert.equal((await planRelease(root)).next, undefined)
  assert.ok(existsSync(join(root, 'versioning/.changeset/config.json')))
})

test('invalid inputs and version drift fail without partially applying a release', async t => {
  const { root, put, get } = fixture(t)
  assert.throws(() => addChange(root, 'patch', 'Other', 'Oops'), /Choose/)
  assert.throws(() => addChange(root, 'bug', 'Fixed', 'Oops'), /Choose/)
  assert.throws(() => addChange(root, 'patch', 'Fixed', '   '), /one line/)
  const path = 'versioning/.changeset/bad.md'
  for (const note of ['not frontmatter', '---\nvijver: patch\n---\nMissing category',
    '---\nvijver: patch\n---\nFixed: Fine\n## [0.14.0]', '---\n{}\n---\nFixed: Empty']) {
    put(path, note)
    await assert.rejects(planRelease(root))
  }
  const before = get('app/Cargo.toml')
  put('app/Cargo.toml', before.replaceAll('\n', '\r\n'))
  assert.equal(syncVersion(root), '0.13.0')
  put('app/package/AppxManifest.xml', '<Identity Name="Vijver" Version="0.12.3.0" />')
  assert.throws(() => syncVersion(root, '0.14.0'), /AppxManifest/)
  assert.equal(get('app/Cargo.toml'), before.replaceAll('\n', '\r\n'))
  for (const bad of ['1.0', '01.0.0', '0.14.0-beta.1', '256.0.0', '1.256.0', '0.1.65536']) {
    assert.throws(() => validateVersion(bad))
  }
})

test('a major needs explicit approval of the exact pending version on main', async t => {
  const { root } = fixture(t)
  addChange(root, 'major', 'Changed', 'Updated the format.')
  const plan = await planRelease(root)
  assert.equal(plan.body, '### Changed\n- Updated the format.')
  assert.equal(plan.next, '1.0.0')
  assert.throws(() => shouldPublish(plan, 'push', 'refs/heads/main'), /approve_major/)
  assert.throws(() => shouldPublish(plan, 'workflow_dispatch', 'refs/heads/main', '2.0.0'))
  assert.throws(() => shouldPublish(plan, 'workflow_dispatch', 'refs/heads/dev', '1.0.0'))
  assert.equal(shouldPublish(plan, 'workflow_dispatch', 'refs/heads/main', '1.0.0'), true)
})

test('a local bare remote receives the tested tree and annotated tag once, retries reject other tags', async t => {
  const { root, git, commit } = fixture(t)
  addChange(root, 'patch', 'Fixed', 'Fixed a crash.')
  commit()
  const source = git('rev-parse', 'HEAD')
  git('init', '--bare', '-b', 'main', 'dist/remote.git')
  git('remote', 'add', 'origin', join(root, 'dist/remote.git'))
  git('push', 'origin', 'main')
  prepare(root, await planRelease(root))
  const tree = git('write-tree')
  git('reset', '--hard', source)
  pushRelease(root, '0.13.1')
  assert.equal(git('cat-file', '-t', 'v0.13.1'), 'tag')
  assert.equal(git('rev-parse', 'origin/main^{tree}'), tree)
  const remote = git('ls-remote', 'origin', 'refs/tags/v0.13.1')
  assert.ok(remote.startsWith(git('rev-parse', 'v0.13.1')))
  git('reset', '--hard', source)
  pushRelease(root, '0.13.1')
  assert.equal(git('rev-parse', 'HEAD'), source)
  git('reset', '--hard', source)
  git('tag', '-fa', 'v0.13.1', '-m', 'Different', source)
  assert.throws(() => pushRelease(root, '0.13.1'), /Refusing/)
  assert.equal(git('ls-remote', 'origin', 'refs/tags/v0.13.1'), remote)
})

test('a concurrent main push rejects the entire release including its tag', async t => {
  const { root, git, put, commit } = fixture(t)
  addChange(root, 'patch', 'Fixed', 'Corrected focus.')
  commit()
  const source = git('rev-parse', 'HEAD')
  prepare(root, await planRelease(root))
  git('reset', '--hard', source)
  put('new-commit.md', 'Another push')
  commit()
  const newer = git('rev-parse', 'HEAD')
  git('init', '--bare', '-b', 'main', 'dist/remote.git')
  git('remote', 'add', 'origin', join(root, 'dist/remote.git'))
  git('push', 'origin', 'main')
  git('reset', '--hard', source)
  assert.throws(() => pushRelease(root, '0.13.1'), /git push --atomic/)
  assert.ok(git('ls-remote', 'origin', 'refs/heads/main').startsWith(newer))
  assert.equal(git('ls-remote', 'origin', 'refs/tags/v0.13.1'), '')
})

test('checksums cover the app and independently versioned widgets before publication', t => {
  const { root, put } = fixture(t)
  const hash = createHash('sha256').update('data').digest('hex')
  for (const ext of ['zip', 'msi']) {
    const name = 'vijver-0.13.1-windows-x64.' + ext
    put('dist/' + name, 'data')
    put('dist/' + name + '.sha256', hash + '  ' + name + '\r\n')
  }
  put('widgets/sample/widget.json', '{"id":"demo","version":"2.2.0"}')
  put('dist/widgets/demo.zip', 'data')
  put('dist/widgets/demo.json', JSON.stringify({ version: '2.2.0', sha256: hash }))
  assert.equal(assets(root, '0.13.1').length, 6)
  put('dist/widgets/demo.zip', 'changed')
  assert.throws(() => assets(root, '0.13.1'), /checksum/)
})

test('a failed asset upload can resume a draft, a published release is never edited', () => {
  let state = ''
  const calls = []
  const gh = (command, verb, ...args) => {
    if (command === 'api') return state
    calls.push(verb)
    if (verb === 'create') {
      assert.ok(args.includes('--verify-tag') && args.includes('--draft'))
      state = 'draft'
    }
    if (verb === 'upload' && calls.length === 2) throw new Error('Upload failed')
    if (verb === 'edit') state = 'published'
  }
  const run = () => publish('0.13.1', ['dist/app.zip'], gh)
  assert.throws(run, /Upload failed/)
  run()
  run()
  assert.deepEqual(calls, ['create', 'upload', 'upload', 'edit'])
})
