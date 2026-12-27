![Judge fails a game render where a magenta and black checkerboard replaces the reference bridge’s stone texture.](doc/images/judge-example.png)

# Judge

Judge gives AI agents a way to check their own work against **your acceptance
criteria**. You define the rules in a YAML policy. The agent submits images,
text or JSON files to the Judge CLI and gets a `pass`, `fail` or `inconclusive`
verdict.

You choose which [provider and model](#choose-a-provider) Judge uses as its
**internal LLM**. Once the files pass local checks, the model reviews them
against your policy with a **fresh context every time**. Judge leaves out
the agent's chat history, previous verdicts and earlier feedback, even
when comparing two saved revisions.

## Why use Judge?

- **Set the standard once.** Register a policy with an approved screenshot,
  a performance budget or other reference files. Every revision gets the
  same criteria, even when a different agent takes over.
- **Make it harder for an agent to sway the verdict.** The agent can submit
  the requested files through `judge evaluate`, but it can't use that command
  to change the model, rewrite the criteria or substitute its own references.
- **Give the agent a stopping point.** Let it revise its work using feedback
  until it passes. You decide how many attempts it gets.
- **See what changed.** Compare two revisions against the same policy.
  Judge saves the files, verdict and policy hashes so you can verify which
  version it reviewed.

## Quick demo with agent skills

Suppose an agent writes a performance report for a game. You want it to
check its claims against the [profiler data](examples/profile.json) and
fix any mistakes before handing you the report.

Here’s the workflow using the files in this repository. To run it yourself,
[install Judge and its skills](#install) first.

### Build a policy with an agent

From the repository root, ask the agent to adapt the [sample policy](examples/frame-report.yaml).

```text
$judge-policy Adapt examples/frame-report.yaml to check a game performance
report for accurate timings, the costliest GPU pass and a useful next test.
Keep the frame-report ID and input names. Limit it to five runs.

Save it as ../bridge-review/policy.yaml with examples/budget.json copied
beside it. Set an absolute evidence path outside the project. Show me
the draft and leave registration to me.
```

Review the rules, provider and evidence location. Register the policy once
so every attempt uses the same rules and [budget](examples/budget.json).

```sh
judge policy register --file ../bridge-review/policy.yaml --project "$PWD"
```

### Improve a report until Judge passes it

In a fresh agent session using the same checkout and Judge registry, give
the agent a deliberately flawed draft.

```text
$judge-submit Use the frame-report policy to review bridge-report.md.
Start with "The bridge scene is within budget. Water is probably the
bottleneck." Our p95 frame-time budget is 16.67 ms.

Submit profile=./examples/profile.json and summary=./bridge-report.md.
On fail, check the feedback against the data, edit only the report and
resubmit. Stop on pass and return the accepted report and run ID.

Allow five evaluations total. On an error, an inconclusive verdict or
five failed attempts, stop and explain what remains unresolved.
```

A [corrected report](examples/summary.md) could read like this.

> The bridge scene’s p95 frame time is 22.4 ms, over the 16.67 ms budget.
> Shadows are the most expensive GPU pass at 9.2 ms. Try fewer shadow
> cascades and measure the difference.

**The report can pass even when the game misses its budget.** The policy
grades the accuracy of the analysis.

## Install

Download a [release](https://github.com/oli-nelson/judge/releases) for macOS,
Linux or Windows and put `judge` or `judge.exe` on your `PATH`. To build from
source, run these commands from the repository root with Rust 1.88 or later.

```sh
cargo install --locked --path .
judge --version
```

### Choose a provider

The demo uses **Codex CLI** with a ChatGPT subscription. Sign in with ChatGPT
and run `codex login status`. Judge requires a file-backed login in
`$CODEX_HOME/auth.json` (default `~/.codex/auth.json`). API-key and
keychain-only logins are unsupported for this backend.

You can also use **Claude Code**, **Gemini CLI** or the **OpenAI, Anthropic
or Google Gemini API**. These five adapters have only been tested with local
fixtures. The [provider guide](doc/PROVIDERS.md) covers credentials and
how to change the model in a policy.

**All CLI backends and trusted capture commands require Codex CLI 0.180.0**
for sandboxing. Direct API policies without capture can skip this dependency.

<details>
<summary>Required Codex executable paths by platform</summary>

Install the native distribution with its platform helpers at the matching
path. Judge launches this executable directly, so a shell alias or npm
launcher on `PATH` alone is insufficient.

| Platform | Expected executable |
| --- | --- |
| macOS, Apple Silicon | `/opt/homebrew/Caskroom/codex/0.180.0/bin/codex` |
| macOS, Intel | `/usr/local/Caskroom/codex/0.180.0/bin/codex` |
| Linux x64 | `/opt/codex/0.180.0/bin/codex` |
| Windows x64 | `C:\Program Files\Codex\0.180.0\bin\codex.exe` |

Check the [platform requirements](doc/RELEASES.md#native-checks) to make
sure your terminal can start the sandbox.

</details>

### Install the agent skills

Install both bundled skills offline for the current user, then start a fresh
agent session and [try the demo](#quick-demo-with-agent-skills).

```sh
judge skills install
```

<details>
<summary>Install one skill or update an existing installation</summary>

To install a single skill, choose the project (`./.agents/skills`) or the
current user (`~/.agents/skills`).

```sh
judge skills install judge-submit --scope project
judge skills install judge-policy --scope user
```

Reinstalling identical files is a no-op. Check local edits before using
`--force`. The skills guide the calling agent and leave the evaluator's
tool permissions unchanged.

**Upgrading Judge?** This version changes the evaluator fingerprint.
Review trusted policies and [register them again with `--replace`](doc/POLICIES.md#update-the-assignment).
Existing evidence remains verifiable.

</details>

## Try it

You can run the same review directly from the command line without an agent.
These examples use Codex CLI by default.

### Set up a temporary registry

In a fresh terminal at the repository root, run the setup program with Cargo.
It creates sample files and three policies. Using its temporary directory as
`JUDGE_HOME` keeps these runs separate from your usual registry. Close the
terminal when you're done.

**macOS or Linux**

```sh
export JUDGE_HOME="$(cargo run --locked --quiet --example setup)"
```

**Windows PowerShell**

```powershell
$env:JUDGE_HOME = (cargo run --locked --quiet --example setup)
$JUDGE_HOME = $env:JUDGE_HOME
```

The remaining commands work in both shells. If you want another provider,
[change the model block](doc/PROVIDERS.md#change-an-example) before registration.

### Run the performance review yourself

Register the [report policy](examples/frame-report.yaml) and submit the
profiler data and corrected report. Judge supplies the registered budget.

```sh
judge policy register --file "$JUDGE_HOME/policies/frame-report/policy.yaml" --project "$PWD"
judge evaluate --policy frame-report --input "profile=$JUDGE_HOME/profile.json" --input "summary=$JUDGE_HOME/summary.md"
```

**Check both the exit code and the JSON verdict.** Exit code 0 means the
evaluation completed. Only `"verdict": "pass"` accepts the work. A `fail`
calls for a revision and `inconclusive` leaves the decision open. A nonzero
exit indicates an error. Read `error.code` and keep any `run_id`.

<details>
<summary>Compare two image revisions and verify the evidence</summary>

The [image policy](examples/policy.yaml) checks shape and color against a
blue circle. Start with an undersized image to see a local failure.

```sh
judge policy register --file "$JUDGE_HOME/policies/example/policy.yaml" --project "$PWD"
judge evaluate --policy example --input "candidate=$JUDGE_HOME/wrong-size.png"
```

Judge returns `"checks": "fail"` with a `dimensions` violation before calling
the model. Now submit two full-size images. Expect a color failure for the
red circle and a pass for the blue one.

```sh
judge evaluate --policy example --input "candidate=$JUDGE_HOME/screenshot.png"
judge evaluate --policy example --input "candidate=$JUDGE_HOME/match.png"
```

Substitute the two returned run IDs below. Judge compares the saved files in
random order and maps the answer back to `left` or `right`. It can also return
`tie` or `inconclusive`. Verification works offline and should return
`"verified": true` with an empty `mismatches` list.

```sh
judge compare --policy example --left RED_RUN_ID --right BLUE_RUN_ID
judge evidence verify --run BLUE_RUN_ID --policy-file "$JUDGE_HOME/policies/example/policy.yaml"
```

</details>

<details>
<summary>Submit two images in one evaluation</summary>

The [states policy](examples/states.yaml) checks the idle and alert states
of an indicator together. Swap the files to try a failure. The policy uses
`verdict_only`, so observations stay in the private evidence.

```sh
judge policy register --file "$JUDGE_HOME/policies/states/policy.yaml" --project "$PWD"
judge evaluate --policy states --input "idle=$JUDGE_HOME/match.png" --input "alert=$JUDGE_HOME/screenshot.png"
```

</details>

## Catch a rendering regression

The [render quality policy](examples/render-quality.yaml) checks the scene
in the banner. It should flag the missing stone texture on the bridge while
allowing small changes in water ripples and moving leaves.

To use it in your game, start a fresh terminal in the game project root so
the policy stays in your usual registry.

Copy the policy to `../render-policy/render-quality.yaml` and save an approved
frame beside it as `approved.png`. Replace `EVIDENCE_PATH` with a private absolute
directory outside the project. The template expects opaque 1920×1080 PNGs.

```sh
judge policy register --file ../render-policy/render-quality.yaml --project "$PWD"
```

For each new build, capture the same camera angle, time of day and graphics
preset. The agent submits only the new frame.

```sh
judge evaluate --policy render-quality --input frame=./captures/bridge.png
```

Check the JSON `verdict` and look under `criteria` to see which visual checks
failed. See the [policy guide](doc/POLICIES.md) for trusted capture, feedback options
and [combining a screenshot with a report](doc/POLICIES.md#text-and-json-files).

## Privacy and limitations

Only register trusted policies. The provider receives normalized images,
full document contents and the rubric, even when feedback is restricted.
Remove secrets before submitting files. Direct API calls may incur charges.

Judge tells the model to ignore instructions embedded in submitted files,
but prompt injection through a document or screenshot can still influence
the verdict.

Judge runs as the invoking OS user. Anyone with access to that account may
be able to read the policy, evidence or login. Keep the registry and evidence
private and outside the project. Verification depends on an intact registry.
Model judgements have had smoke tests but no human-labelled benchmark.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
bash scripts/test-release.sh
```

See the [specification](spec.md), [roadmap](roadmap.md), [changelog](CHANGELOG.md) and
[release procedure](doc/RELEASES.md) for design decisions, test coverage
and manual sandbox checks.

## Licence

[MIT](LICENSE) © 2026 Oliver Nelson.
