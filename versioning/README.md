# Vijver releases

Vijver uses the [Changesets release planner](https://github.com/changesets/changesets/tree/main/packages/get-release-plan) in this private npm project. It calculates one version for the app. Widgets retain their own versions in `widget.json`. The website has a separate npm project. Nothing here publishes to npm.

## Record a change

From the repository root, use Node.js 24 and run `npm ci --prefix versioning --ignore-scripts` after cloning or changing the lockfile. Then run the interactive command or supply all three arguments.

```powershell
npm --prefix versioning run changeset

# Alternatively, supply the bump, category and text.
npm --prefix versioning run changeset -- patch Fixed "Restored keyboard focus after closing Settings."
npm --prefix versioning run preview
```

Commit the resulting file under [`.changeset/`](.changeset/) with the implementation and tests. You can also write a uniquely named Markdown file by hand.

```markdown
---
"vijver": minor
---

Added: Pin a different sidebar profile to each display.
```

Use one file per change. Write a single line of Markdown after the front matter. The category controls where the note appears in [CHANGELOG.md](../CHANGELOG.md).

| Category | Use for |
| --- | --- |
| Added | New features or capabilities |
| Changed | Changes to existing behaviour, including performance improvements |
| Fixed | Corrections to defects |

Choose the bump separately. Use `patch` for fixes, `minor` for new features or changes in behaviour before 1.0, and `major` for a deliberate major release. Changesets picks the highest bump. Two patches and a minor starting from 0.13.0 produce 0.14.0. Empty categories are omitted. Pending files take the place of an Unreleased section.

## Review a branch

- `npm --prefix versioning run preview` prints the proposed version and notes without writing files.
- `npm --prefix versioning run check` checks the npm package and lockfile, app Cargo manifest and lockfile, and four-part Windows package version.
- `npm --prefix versioning test` exercises the release process with temporary Git repositories and simulated GitHub release calls.
- The **Release → plan** job shows the preview in the GitHub Actions run summary. Pull requests to `main` that change the app or widgets need a new changeset. Markdown, website, gallery, release tooling and Windows test script changes alone are exempt. A direct push without pending changesets leaves the app version alone.

## Publish from main

The [release workflow](../.github/workflows/release.yml) runs on pushes to `main`, including merged pull requests. Batch changes on a branch or in local commits before pushing. The repository must allow GitHub Actions to write contents, push the release commit directly to `main` and create `v*` tags. Check branch and tag rules before the first release.

1. The planner consumes pending notes, dates the new section using the triggering commit's UTC date, and prepares one patch with the version files, changelog and changeset deletions. The release description contains the new section's body and [installation instructions](../.github/release-notes.md).
2. A Windows runner applies the patch to the triggering commit, verifies version agreement, runs the app and notification tests, builds the ZIP, builds and tests the MSI, and packs the widgets.
3. Only the publisher gets write access. It checks the hashes, applies the tested patch, and pushes the generated commit and annotated tag together. It uploads assets to a draft before publishing. The workflow uses the built-in GitHub token. Pushing a tag by hand does not start a build.
4. On your clean local `main`, run `git pull --ff-only` before your next change. If you have local commits, integrate the new release commit before pushing again.

Automatic releases use stable three-part versions within Windows Installer's numeric limits. To approve a major, review the proposed version and notes, then open **Actions → Release → Run workflow**, select `main` and enter that exact version (for example `1.0.0`) in `approve_major`. Leave the field empty to build downloadable test artifacts on the selected branch without committing, tagging or publishing. A test build includes pending changesets if present.

## Recovery

- **Tests or packaging failed** — Fix the failure and push again. The changesets remain on `main` until the commit and tag are pushed.
- **Main advanced during the build** — Git rejects the stale push atomically. The next run includes outstanding changesets. Check the newest run before retrying an older one.
- **Commit and tag pushed, upload interrupted** — Re-run the failed job on the original Actions run while its artifacts are available. The publisher checks the tag's parent and tree against the tested patch, resumes the draft and skips an already published release. A different existing tag blocks the release. Never move a published tag.
- **A branch or tag rule blocked the push** — Review the repository's rules and workflow permissions. A rejected atomic push leaves both remote refs unchanged.
