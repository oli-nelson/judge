![Judge fails a game render where a magenta and black checkerboard replaces the reference bridge’s stone texture.](doc/images/judge-example.png)

# Judge

Judge is a Rust CLI that checks **images, text and JSON files** against a YAML
policy. Combine screenshots, source code, logs or reports in one submission.
Give an agent the policy ID and input names. Judge checks the files locally,
asks the selected model to apply the rubric and saves the verdict and evidence.

Use **Codex CLI, Claude Code or Gemini CLI**, or call the **OpenAI, Anthropic
or Google Gemini API** directly. The [provider guide](doc/PROVIDERS.md) covers
credentials, sandbox requirements and example model blocks. The five new
adapters have been tested with local fixtures only.

[Policy guide](doc/POLICIES.md) · [Examples](#try-it) · [Agent skills](#install-the-agent-skills) · [Agent loop](#improve-a-report-until-judge-passes-it) · [Changelog](CHANGELOG.md) · [Releases](doc/RELEASES.md)

## Install the agent skills

Once you [install Judge](#install), you can install both bundled skills offline.

```sh
judge skills install
judge skills install judge-submit --scope project
judge skills install judge-policy --scope user
```

The first command installs both for the current user. The other commands
install one skill under the project's `./.agents/skills` or the user's
`~/.agents/skills`. Reinstalling identical content is a no-op. Check local
edits before using `--force` to replace bundled files.

Start a fresh agent session after installation. These skills guide the agent
doing the work. Neither changes the evaluator's tool permissions.

### Build a policy with an agent

From the Judge checkout, give the policy author this prompt. If you already
registered `frame-report`, [skip to the agent loop](#improve-a-report-until-judge-passes-it).

```text
$judge-policy Create a policy called frame-report to review a game
performance report. Save it as ../bridge-review/policy.yaml. Copy
examples/budget.json beside it as a fixed reference named budget.

Accept two direct inputs named profile (JSON, up to 32768 bytes) and
summary (UTF-8 Markdown, up to 8192 bytes). Grade accuracy first. Require
the scene, p95 frame time in ms and correct comparison with the budget.
Then require the costliest GPU pass and one investigation grounded in
the measurements. The report can pass even if the game misses its budget.

Use Codex CLI, observations, five runs and no optional tools. Resolve
../bridge-evidence to an absolute path for evidence. Show me the YAML
and registration command for review. Leave registration to me.
```

Review the draft against the [example policy](examples/frame-report.yaml).
When satisfied, register it from the checkout root.

```sh
judge policy register --file ../bridge-review/policy.yaml --project "$PWD"
```

### Improve a report until Judge passes it

Start a separate agent session in the same checkout with the same
`JUDGE_HOME`. The agent edits the report and runs Judge after each revision.
**Only a passing evaluation ends the loop successfully.**

```text
$judge-submit Improve bridge-report.md using examples/profile.json.
Our p95 frame-time budget is 16.67 ms. If the report is missing, start
with this draft and evaluate it first.
"The bridge scene is within budget. Water is probably the bottleneck."

Edit only bridge-report.md. Keep the measurements and policy unchanged.
Run this command from the checkout root on the initial draft and after
each revision.

judge evaluate --policy frame-report --input profile=./examples/profile.json --input summary=./bridge-report.md

Read the JSON and record each run_id. Make at most five evaluations.
- Exit 0 and verdict "pass" means success. Stop immediately and give me
  the accepted report and run_id.
- On "fail", check the feedback against the profiler data, correct the
  report and evaluate the revised file. Never resubmit an unchanged draft.
- On "inconclusive", a command error, missing verdict or exhausted budget,
  stop and explain what remains unresolved. If the fifth attempt fails,
  report the remaining issues and last run_id without claiming success.
```

For the [sample profile](examples/profile.json), a useful revision would
report a p95 of 22.4 ms against a 16.67 ms budget and suggest testing fewer
shadow cascades. Shadows cost 9.2 ms, the largest measured GPU pass.

## Catch a rendering regression

After a shader change, the bridge in your game still casts a shadow, but its
stonework has turned into a magenta checkerboard. The [render quality
policy](examples/render-quality.yaml) should fail that frame for missing
materials while allowing small changes in water ripples and moving leaves.

Copy the policy to `../render-policy/render-quality.yaml` and save an approved
frame beside it as `approved.png`. Replace `EVIDENCE_PATH` with a private absolute
directory outside the project. The template expects opaque 1920×1080 PNGs.
Register it once from the game project root.

```sh
judge policy register --file ../render-policy/render-quality.yaml --project "$PWD"
```

For each new build, capture the same camera angle, time of day and graphics
preset. The agent submits only the new frame.

```sh
judge evaluate --policy render-quality --input frame=./captures/bridge.png
```

Check the JSON `verdict` and look under `criteria` to see which visual checks failed.

## Install

Build from the repository root with Rust 1.88 or later, or extract the
`judge` or `judge.exe` binary from a [release](https://github.com/oli-nelson/judge/releases)
for your platform and put it on your PATH.

```sh
cargo install --locked --path .
judge --version
```

**Codex CLI 0.180.0** provides the sandbox for CLI backends and trusted
capture commands. Direct API policies without capture can skip this step. Judge
launches the native executable at a fixed path. Install the matching Codex
distribution there, including its platform helpers. A shell alias or npm
launcher on PATH is insufficient.

| Platform | Expected executable |
| --- | --- |
| macOS, Apple Silicon | `/opt/homebrew/Caskroom/codex/0.180.0/bin/codex` |
| macOS, Intel | `/usr/local/Caskroom/codex/0.180.0/bin/codex` |
| Linux x64 | `/opt/codex/0.180.0/bin/codex` |
| Windows x64 | `C:\Program Files\Codex\0.180.0\bin\codex.exe` |

For the `codex-cli` backend, sign in with ChatGPT and check `codex login status`.
Judge needs a file-backed login in `$CODEX_HOME/auth.json` (default
`~/.codex/auth.json`). API-key and keychain-only logins are unsupported.
The terminal must allow Codex to create its sandbox. Check the
[platform requirements](doc/RELEASES.md#native-checks) before using real data.

**Upgrading an existing installation?** The evaluator fingerprint has changed.
Review trusted policies and [register them again with `--replace`](doc/POLICIES.md#update-the-assignment).
Existing evidence remains verifiable.

## Try it

These examples default to Codex CLI. To use a different backend, [change the
model block](doc/PROVIDERS.md#change-an-example) after setup and before registration.
Run from a source checkout with `judge` installed. The setup
program creates three policy bundles, sample images and a performance
report in a new temporary directory. It prints the directory path. Set
`JUDGE_HOME` to that path in a **fresh terminal** to keep the demo separate
from your usual assignments. Close the terminal to return to your usual setup.

**macOS or Linux**

```sh
export JUDGE_HOME="$(cargo run --locked --quiet --example setup)"
```

**Windows PowerShell**

```powershell
$env:JUDGE_HOME = (cargo run --locked --quiet --example setup)
$JUDGE_HOME = $env:JUDGE_HOME
```

The remaining commands work in both shells.

### 1. Register a reference and evaluate one image

The [example policy](examples/policy.yaml) checks shape and color. The owner
registers it once for the current project. Judge snapshots the YAML and
`reference.png` together and returns the policy version and `direct_inputs`.

```sh
judge policy register --file "$JUDGE_HOME/policies/example/policy.yaml" --project "$PWD"
judge evaluate --policy example --input "candidate=$JUDGE_HOME/wrong-size.png"
```

This first run fails locally without a model call. The relevant JSON fields are

```json
{
  "checks": "fail",
  "verdict": "fail",
  "violations": [{ "input": "candidate", "check": "dimensions", "expected": [512, 384] }]
}
```

Now submit two full-size images. These calls send the normalized images and
rubric to the configured provider. Expect a color failure for the red
circle and a pass for the blue one. Save the two `run_id` values.

```sh
judge evaluate --policy example --input "candidate=$JUDGE_HOME/screenshot.png"
judge evaluate --policy example --input "candidate=$JUDGE_HOME/match.png"
```

**Read the JSON verdict.** Exit code 0 means the evaluation completed.
A verdict can be `pass`, `fail` or `inconclusive`. For automation, require both
exit code 0 and `verdict == "pass"`. Errors use `error.code` and a nonzero exit.

### 2. Submit two files under one policy

The [states policy](examples/states.yaml) checks that the idle indicator
matches the reference and that only the fill changes when it enters the
alert state. Registration returns `["idle", "alert"]`. Supply each name once.

```sh
judge policy register --file "$JUDGE_HOME/policies/states/policy.yaml" --project "$PWD"
judge evaluate --policy states --input "idle=$JUDGE_HOME/match.png" --input "alert=$JUDGE_HOME/screenshot.png"
```

Expect a pass. Swap the files to try a failure. This policy uses
`verdict_only`, so the response omits criterion observations. The private
evidence still records them.

### 3. Compare revisions and verify a run

Replace `RED_RUN_ID` and `BLUE_RUN_ID` with the full-size runs from step 1.
Judge checks the saved evidence, randomizes the presentation order and maps
the result back to `left` or `right`. It can also return `tie` or `inconclusive`.

```sh
judge compare --policy example --left RED_RUN_ID --right BLUE_RUN_ID
judge evidence verify --run BLUE_RUN_ID --policy-file "$JUDGE_HOME/policies/example/policy.yaml"
```

Verification works offline. Check for `"verified": true` and an empty
`mismatches` list. The [policy guide](doc/POLICIES.md) explains how to adapt
these examples to your project, update a policy and interpret failures.

### 4. Check a performance report against profiler data

The [frame report policy](examples/frame-report.yaml) pins a [frame-time
budget](examples/budget.json) for the bridge scene. An agent submits the
[profiler output](examples/profile.json) and a [Markdown summary](examples/summary.md).
Use the same demo directory from setup.

```sh
judge policy register --file "$JUDGE_HOME/policies/frame-report/policy.yaml" --project "$PWD"
judge evaluate --policy frame-report --input "profile=$JUDGE_HOME/profile.json" --input "summary=$JUDGE_HOME/summary.md"
```

The example summary correctly reports 22.4 ms against a 16.67 ms budget.
It should pass because the policy grades the report's accuracy and diagnosis.
Try changing the summary to claim the scene met its budget. Malformed JSON
fails locally before the model sees the report.

Use [text and JSON checks](doc/POLICIES.md#text-and-json-files) for other
files or to combine a screenshot with a report. The provider receives the
full contents of every accepted input. Remove secrets before submitting.

## Privacy and limitations

Only register trusted policies. The CLI runs as the invoking OS account.
Owner and submitter are workflow roles. Anyone with access to that account
may be able to read the policy, evidence or login directly. Keep the registry
and evidence private and outside the project. Verification depends on an
intact registry. The model has had smoke tests, with no human-labelled benchmark.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
bash scripts/test-release.sh
```

See the [specification](spec.md), [roadmap](roadmap.md) and
[release procedure](doc/RELEASES.md) for design decisions, test coverage
and manual sandbox checks.

## Licence

[MIT](LICENSE) © 2026 Oliver Nelson.
