import { getReleasePlan } from '@changesets/get-release-plan'
import { execFileSync } from 'node:child_process'
import { appendFileSync, mkdirSync, readFileSync, unlinkSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { render } from './changeset.mjs'
import { repo, syncVersion, validateVersion } from './sync-version.mjs'

const git = (root, ...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim()

export async function planRelease(root) {
  const current = syncVersion(root)
  const { changesets, releases, preState } = await getReleasePlan(join(root, 'versioning'))
  if (preState) throw new Error('Prerelease mode is not supported by the stable MSI workflow')
  const body = render(changesets)
  const release = releases[0]
  if (!changesets.length) return { current, changesets, body }
  if (releases.length !== 1 || release.name !== 'vijver' || release.oldVersion !== current ||
      release.changesets.length !== changesets.length) throw new Error('Unexpected Changesets plan')
  validateVersion(release.newVersion)
  return { current, changesets, body, next: release.newVersion, bump: release.type }
}

export function checkPullRequest(root, base, plan) {
  if (!/^[a-f0-9]{40}$/.test(base)) throw new Error('Expected the PR base commit')
  const paths = filter => git(root, 'diff', '--name-only', '-z', '--no-renames',
    '--diff-filter=' + filter, base + '...HEAD').split('\0')
  const product = paths('ACDMRT').some(path => /^(app|widgets)\//.test(path) &&
    !/\.md$/i.test(path) && !/^app\/scripts\/(?:release|test-[^/]+)\.ps1$/.test(path))
  const added = new Set(paths('A'))
  if (product && !plan.changesets.some(({ id }) => added.has('versioning/.changeset/' + id + '.md'))) {
    throw new Error('Include a new changeset for app or widget changes. Run npm --prefix versioning run changeset')
  }
}

export function shouldPublish(plan, event, ref, approval) {
  if (approval) {
    if (event !== 'workflow_dispatch' || ref !== 'refs/heads/main' ||
        plan.bump !== 'major' || approval !== plan.next) {
      throw new Error('Major approval must match the pending major version on main')
    }
    return true
  }
  if (event !== 'push' || ref !== 'refs/heads/main' || !plan.next) return false
  if (plan.bump === 'major') {
    throw new Error('Review the major release, then run Release on main with approve_major=' + plan.next)
  }
  return true
}

// Prepare in a clean CI checkout. Both the Windows runner and the publisher apply
// this exact patch to the triggering SHA. A retry uses the same UTC date.
export function prepare(root, plan) {
  if (!plan.next || git(root, 'status', '--porcelain', '--untracked-files=no')) {
    throw new Error('Expected pending changesets and a clean checkout')
  }
  const sources = plan.changesets.map(({ id }) => 'versioning/.changeset/' + id + '.md')
  git(root, 'ls-files', '--error-unmatch', '--', ...sources)
  const date = new Date(Number(git(root, 'show', '-s', '--format=%ct', 'HEAD')) * 1000).toISOString().slice(0, 10)
  const path = join(root, 'CHANGELOG.md')
  const history = readFileSync(path, 'utf8')
  const first = history.search(/^## \[/m)
  if (first < 0 || !history.slice(first).startsWith('## [' + plan.current + '] - ') ||
      history.includes('## [' + plan.next + ']')) throw new Error('Unexpected changelog version or duplicate heading')
  const section = '## [' + plan.next + '] - ' + date + '\n\n' + plan.body + '\n\n'
  const install = readFileSync(join(root, '.github/release-notes.md'), 'utf8').trim()
  const files = syncVersion(root, plan.next)
  writeFileSync(path, history.slice(0, first) + section + history.slice(first))
  for (const source of sources) unlinkSync(join(root, source))
  syncVersion(root)
  git(root, 'add', '--', ...files, 'CHANGELOG.md', ...sources)
  git(root, 'diff', '--cached', '--check')
  const out = join(root, 'dist/plan')
  mkdirSync(out, { recursive: true })
  git(root, 'diff', '--cached', '--binary', '--output=dist/plan/release.patch')
  writeFileSync(join(out, 'notes.md'), plan.body + '\n\n' + install + '\n')
}

async function main(mode, env) {
  const plan = await planRelease(repo)
  const summary = plan.next ? '## Vijver ' + plan.next + '\n\n' + plan.body : 'No pending Vijver changesets.'
  console.log(summary)
  if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY, summary + '\n')
  if (mode === 'preview') {
    if (env.PR_BASE) checkPullRequest(repo, env.PR_BASE, plan)
    return
  }
  if (mode !== 'ci' || !env.GITHUB_OUTPUT) throw new Error('Use npm run preview outside CI')
  const publish = shouldPublish(plan, env.GITHUB_EVENT_NAME, env.GITHUB_REF, env.APPROVE_MAJOR)
  if (plan.next) prepare(repo, plan)
  const build = publish || env.GITHUB_EVENT_NAME === 'workflow_dispatch'
  const outputs = { build, publish, pending: Boolean(plan.next), version: plan.next ?? plan.current }
  for (const [key, value] of Object.entries(outputs)) appendFileSync(env.GITHUB_OUTPUT, key + '=' + value + '\n')
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await main(process.argv[2], process.env)
}
