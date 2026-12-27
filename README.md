# Judge

Judge evaluates a candidate image against named references and a YAML rubric.
Follow progress in the [roadmap](roadmap.md). The [spec](spec.md)
describes the intended release.

## Try it

The live adapter targets Apple Silicon macOS with Rust 1.88 or later and
Codex CLI 0.180.0 installed at
`/opt/homebrew/Caskroom/codex/0.180.0/bin/codex`. It expects a current
ChatGPT login in `$CODEX_HOME/auth.json` (default `~/.codex/auth.json`).
Check with `codex login status`. Keychain-only and API-key logins are
unsupported. Run from a terminal that allows creating a macOS sandbox.

The setup example creates a fresh temporary directory with a blue circle
reference, a red candidate and a matching blue candidate. Each evaluation
sends the two normalized images and rubric to Codex using your subscription.

```sh
cargo build --locked
export JUDGE_HOME="$(cargo run --locked --quiet --example setup)"
target/debug/judge policy register --file "$JUDGE_HOME/policies/example/policy.yaml" --project "$PWD"
target/debug/judge evaluate --policy example --input "candidate=$JUDGE_HOME/screenshot.png"
target/debug/judge evaluate --policy example --input "candidate=$JUDGE_HOME/match.png"
```

Expect a color failure followed by a pass. Inspect the JSON `verdict`.
Exit code 0 means the evaluation completed, including a failed or
inconclusive judgement. Codes 2, 3 and 4 indicate invalid arguments,
policy or budget errors, and operational failures respectively.

## Policy and evidence

Registration installs a snapshot in `$JUDGE_HOME` (default `~/.judge`).
Use only trusted policy bundles. Registering authorizes the model provider
to receive the rubric and normalized inputs. Use `--replace` for intentional
changes. Each ID selects one project per OS account. Keep Judge state and
the absolute evidence directory outside that project.

The [example template](examples/policy.yaml) uses an absolute evidence path
supplied by setup. Repeat `--input NAME=PATH` for each direct input. Every
criterion lists its input IDs, including at least one candidate. The model
receives the images in policy order and instructions to use only the listed
inputs per criterion. All share one model context. The adapter limits the
expanded comparison to 20 images. Tool grants are currently rejected.

The example stores records under
`$JUDGE_HOME/evidence/<policy_version>/<run_id>/`. Before starting work Judge charges a slot in the local ledger.
A completed run has a verified record digest. Failed and interrupted runs
remain charged. The next evaluation or verification marks abandoned reservations
interrupted. Inspect a run by substituting its JSON run ID below.

```sh
target/debug/judge evidence verify --run RUN_ID --policy-file "$JUDGE_HOME/policies/example/policy.yaml"
```

Omit `--policy-file` to verify only the stored record, policy snapshot,
manifest and normalized image files. The ledger lives outside evidence.
Treat both locations as private. Even with verdict-only feedback, evidence
retains model observations. The example directory is temporary and may be
removed by the OS.

Judge stages images under neutral names and starts a fresh Codex process
with a restricted filesystem and network profile. The profile grants read
access to the selected login file and permits ChatGPT and authentication
hosts. The inner session runs with shell tools, web search, plugins and
subagents disabled, without loading user configuration. Judge does not
fall back to API billing or unsandboxed execution.

This prototype assumes cooperative local users. Anyone with the same file
access can change policies, evidence and budget reservations. The hashes
record what was evaluated. Evidence checks require an intact registry. Capture, comparison and skill installation are future work.

## Check the build

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# Separate macOS sandbox test using dummy files, without a model call
cargo test --locked sandbox_restricts_reads_and_writes -- --ignored
```
