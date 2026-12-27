# Releasing Judge

Keep user-facing changes in [CHANGELOG.md](../CHANGELOG.md) under
`## [Unreleased]`. The release workflow dates the section in UTC, keeps
older entries in place and opens a fresh section at the top. Only the
changelog is committed during publication.

## Request a release

1. Review the unreleased notes and complete the [native checks](#native-checks).
2. Commit and push the source branch. Keep it at the tested commit until the
   workflow finishes.
3. In **Actions → Release → Run workflow**, select that branch and enter
   the version. Alternatively, with an authenticated GitHub CLI, run one
   of these commands from a clean checkout matching `origin`.

   ```sh
   bash scripts/release.sh 0.1.0
   # Or request a preview
   bash scripts/release.sh 0.2.0-rc.1
   ```

The helper dispatches the workflow and supplies the expected commit SHA.
It leaves local files, commits, branches and tags alone. Versions accept an
optional `v` prefix and three components from 0 to 9999 without leading zeroes.
Append `-alpha.N`, `-beta.N` or `-rc.N` for prereleases. These stay out of the
latest stable release slot.

## What runs

[Offline validation](../.github/workflows/validate.yml) runs on pushes and
pull requests. It tests the release scripts on Ubuntu and runs rustfmt,
strict Clippy and locked Rust tests on each native target. No Codex login
or model calls are required.

The [Release workflow](../.github/workflows/release.yml) serializes requests.

1. **Validate** the branch, source SHA, version, tag availability and release
   scripts. Prepare the promoted changelog and notes from just the new section.
2. **Build** the exact source SHA on every runner. Set the requested version
   in each disposable checkout's Cargo manifest and lockfile, run the native
   checks from CI, build the release binary and verify its `--version`.
3. **Publish** after all builds succeed. Check the branch again, commit the
   changelog, and push that commit and an annotated `v<version>` tag atomically.
   An exact lease prevents a concurrent branch update from being overwritten.
   Upload archives and `SHA256SUMS` to a draft before publishing it.

| Platform | Runner | Archive suffix |
| --- | --- | --- |
| Apple Silicon macOS | `macos-15` | `macos-arm64` |
| Intel macOS | `macos-15-intel` | `macos-x64` |
| Linux x64 (GNU) | `ubuntu-24.04` | `linux-x64` |
| Windows x64 (MSVC) | `windows-latest` | `windows-x64` |

Download `judge-<version>-<suffix>.tar.gz` and `SHA256SUMS` from the same
release. Compare the archive's SHA-256 with its entry before extracting.
Each archive contains the native CLI with embedded skills and the MIT licence.
Packages are unsigned and macOS binaries are not notarized. Codex is installed
separately. Repository development versions stay unchanged.

## Native checks

The CI suite uses a test backend and loopback HTTP fixtures. Before a release, check the following on each
target with the [specified Codex executable](../README.md#install).

- **macOS** requires permission to create a sandbox and write to `/private/tmp`.
- **Linux** requires working Codex sandbox support, including Bubblewrap,
  user namespaces and a writable `/var/tmp`.
- **Windows** requires permission to create file symlinks for the Codex login
  and support for the elevated Codex sandbox. Skill installation copies files
  and needs no symlink privileges. Use a private local evidence
  directory with restrictive inherited permissions. The Windows capture
  program must be a native executable.

Run `cargo test --locked -- --ignored` with dummy files to check sandbox read
and write restrictions. This also tests trusted capture on macOS and Linux.
On Windows exercise capture with a trusted fixture executable. Check
that unrelated project files cannot be read, staged inputs cannot be changed,
and a timed-out capture leaves no child process running.

Extract the actual archive, check `judge --version` and run
`judge skills install --scope project` in a temporary project. Check that
`.agents/skills` and `.claude/skills` contain independent copies. Then
follow the [quickstart](../README.md#try-it) with
synthetic inputs. Check the [terminal report](../README.md#read-the-result)
with `--pretty` in a narrow terminal and with output redirected. Check that
the redirected report contains no color escapes and that omitting the flag
returns JSON. Confirm a local failure, a live visual pass and failure,
two-file evaluation, comparison and evidence verification. Live evaluations
use the selected account. Verify new providers with approved test data and credentials before relying on them. API usage may be billable. A green build alone cannot certify these checks.

## Repository permissions and recovery

Enable Actions and allow the publish job's `GITHUB_TOKEN` to write repository
contents. Branch and tag rules must permit the release commit and tag. Only
the publish job asks for write access.

- If validation or a build fails, the release has changed no remote refs.
- If the branch moves, review the new head and request another run. A rejected
  atomic push leaves both refs unchanged.
- If publication fails after the push, use **Re-run failed jobs** in the
  **same workflow run**. Rerunning validation would reject the existing tag.
  The finalizer checks the original parent, run ID, changelog, ancestry and
  release notes before resuming a draft.
- Published assets are never replaced. Investigate conflicting ownership or
  expired artifacts manually. Avoid deleting tags or rewriting release history.

## Rehearse locally

```sh
bash scripts/test-release.sh
```

Requires Bash, Git, awk, tar, jq and shasum. The rehearsal uses disposable
local remotes, fake binaries and a simulated GitHub CLI. It checks version
stamping, packaging, changelog rollover, dispatch guards, branch races, rejected
pushes, upload recovery, checksums and published-release immutability.
