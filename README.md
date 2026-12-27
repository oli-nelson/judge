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

## Install the agent skills

After testing the example, use `cargo install --locked --path .` to put
`judge` on your Cargo bin path. The binary contains both skills, so installing
them works offline without an assignment or model login.

```sh
# Both skills for the current user
judge skills install

# Only the submission skill in the current project
judge skills install judge-submit --scope project

# Only the policy authoring skill for this user
judge skills install judge-policy --scope user
```

Open a fresh agent session in the project. Ask `$judge-policy` to draft a
policy and provide a public submission contract. Once the owner registers
it, ask `$judge-submit` to evaluate a candidate with that policy ID. Neither
skill grants administration privileges or changes the internal judge's tools.

User installs use `$HOME/.agents/skills`. Project installs use
`./.agents/skills` from the directory where you invoke Judge. Reinstalling
identical content is a no-op. Check local edits before using `--force` to
replace bundled files. The installer refuses symlink destinations and
preserves unrelated files.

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
expanded comparison to 20 images.

### Compare two revisions

Use the run IDs of two completed evaluations under the same assignment
and version. Both must have passed deterministic checks, even if the model
rejected their visual results.

```sh
target/debug/judge compare --policy example --left RUN_ID_1 --right RUN_ID_2
```

Judge rechecks the saved images and records, then randomly presents the two
sets to Codex as A and B. The first non-tied criterion in policy order
decides the result. Identical images tie without a model call. Comparison
uses one budget slot. Winning a comparison does not imply acceptance.

### Trusted capture

Replace a direct input's source with this block and register again.

```yaml
source:
  type: capture
  command: ["./collect.sh", "--theme", "light"]
  timeout_seconds: 30
```

Only the program itself is pinned. Supply a self-contained executable or
script with a shebang inside the policy directory. Judge stages the verified
bytes in a disposable policy directory, passes the fixed arguments directly
and sets `JUDGE_PROJECT` and `JUDGE_OUTPUT`. The project is read-only and
the output path must be a new regular file. For example, a fixture script
could run `cat "$JUDGE_PROJECT/screen.png" > "$JUDGE_OUTPUT"`. Do not pass an
input for this ID. A script copying a project file proves only which bytes
it collected. The trusted script must isolate any application under test
from its own output. Never launch untrusted project code with the script's
permissions.

### Feedback and tool access

Set `confidential: true` together with `feedback: verdict_only` to suppress
observations and disable all optional tools. Observations mode can reveal
reference and rubric details. Input and output filtering cannot protect
against direct access to local files.

A nonconfidential policy can set `model.capabilities.web_search: true` or
list names in `model.capabilities.skills` and `model.capabilities.mcp_servers`.
The owner must first put self-contained skill instructions at
`$JUDGE_HOME/capabilities/skills/NAME/SKILL.md` and HTTPS MCP endpoints at
`$JUDGE_HOME/capabilities/mcp/NAME.url` as applicable. Skill text is included
directly in the prompt. No skill scripts or ambient skills are loaded. Each
endpoint is a single HTTPS URL without credentials, port, query or fragment.
The model can contact the listed servers and send them data. Only approve
trusted destinations. Changes require re-registration.

### Evidence

The example stores records under
`$JUDGE_HOME/evidence/<policy_version>/<run_id>/`. Before starting work
Judge charges a slot in the local ledger.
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
hosts by default. The inner session runs with shell tools, plugins and
subagents disabled, without loading user configuration. Judge does not
fall back to API billing or unsandboxed execution.

## Limitations

The standalone CLI uses the invoking account. Owner and submitter roles are
workflow conventions within that account. The model sandbox and feedback
filtering do not restrict an agent's direct access to local state. Evidence
verification relies on the registry remaining intact. Model
quality has only been smoke-tested. The human-labelled benchmark was skipped.

## Check the build

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# Separate macOS sandbox test using dummy files, without a model call
cargo test --locked -- --ignored
```
