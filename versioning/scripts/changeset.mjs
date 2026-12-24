import { randomUUID } from 'node:crypto'
import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline/promises'
import { fileURLToPath } from 'node:url'
import { repo } from './sync-version.mjs'

const categories = ['Added', 'Changed', 'Fixed']
const bumps = ['patch', 'minor', 'major']

function validate(bump, category, text) {
  if (!bumps.includes(bump)) throw new Error('Choose patch, minor or major')
  if (!categories.includes(category)) throw new Error('Choose Added, Changed or Fixed')
  if (!text?.trim() || /[\r\n]/.test(text)) throw new Error('Write one line of release notes')
}

export function addChange(root, bump, category, text) {
  validate(bump, category, text)
  const slug = text.toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 40).replace(/-$/, '')
  const name = (slug || 'change') + '-' + randomUUID().slice(0, 8) + '.md'
  const path = join(root, 'versioning/.changeset', name)
  const content = '---\n"vijver": ' + bump + '\n---\n\n' + category + ': ' + text.trim() + '\n'
  writeFileSync(path, content, { flag: 'wx' })
  return path
}

export function render(changesets) {
  const groups = new Map(categories.map(category => [category, []]))
  for (const { id, releases, summary } of changesets.toSorted((a, b) => a.id.localeCompare(b.id, 'en'))) {
    try {
      if (releases.length !== 1 || releases[0].name !== 'vijver') throw new Error('Expected a single vijver bump')
      const match = /^(Added|Changed|Fixed):[ \t]+(.+)$/.exec(summary.trim())
      if (!match) throw new Error('Use one line beginning with Added:, Changed: or Fixed:')
      const [, category, text] = match
      validate(releases[0].type, category, text)
      groups.get(category).push('- ' + text.trim())
    } catch (error) {
      throw new Error(id + '.md — ' + error.message)
    }
  }
  return [...groups].filter(([, entries]) => entries.length)
    .map(([category, entries]) => '### ' + category + '\n' + entries.join('\n')).join('\n\n')
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  let [bump, category, ...words] = process.argv.slice(2)
  if (!bump) {
    const input = createInterface({ input: process.stdin, output: process.stdout })
    try {
      bump = (await input.question('Version bump (patch/minor/major) ')).trim()
      category = (await input.question('Category (Added/Changed/Fixed) ')).trim()
      words = [await input.question('Release note ')]
    } finally { input.close() }
  }
  console.log('Created ' + addChange(repo, bump, category, words.join(' ')))
}
