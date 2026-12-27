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
- **Choose what the agent sees.** Publish a reference or a short explanation
  of a criterion while keeping the detailed grading rule private.
- **Make it harder for an agent to sway the verdict.** The agent can submit
  the requested files through `judge evaluate`, but it can't use that command
  to change the model, rewrite the criteria or substitute its own references.
  Judge sends grading rules as system or developer instructions and keeps
  the files being judged in the user message.
- **Give the agent a stopping point.** Let it revise its work using feedback
  until it passes. Set a retry limit in the agent's instructions if needed.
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
Keep the frame-report ID and input names. Publish the budget and a
short explanation of each check. Keep the detailed accuracy rule private.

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

In a fresh session with the same checkout and registry, give the agent a
deliberately flawed draft. The submission skill uses `judge policy describe`
to find the required inputs and [public guidance](doc/POLICIES.md#control-what-agents-can-see)
without calling a model.

```text
$judge-submit Use the frame-report policy to review bridge-report.md.
Start with "The bridge scene is within budget. Water is probably the
bottleneck." Read the published budget with --reference budget.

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
judge skills install --pretty
```

Judge writes independent copies for Codex and Claude Code. The installer
uses ordinary files on macOS, Linux and Windows. It needs no symlink
privileges.

| Scope | Codex | Claude Code |
| --- | --- | --- |
| User (default) | `~/.agents/skills/` | `~/.claude/skills/` if `~/.claude/` already exists |
| Project (`--scope project`) | `./.agents/skills/` | `./.claude/skills/` |

On Windows, `~` denotes your user profile, typically `%USERPROFILE%`.
Run a project install from the repository root to create both directories
even if Claude Code isn't installed locally. You can commit both copies.

<details>
<summary>Install one skill or update an existing installation</summary>

Pass a skill name to install only that skill in the selected scope.

```sh
judge skills install judge-submit --scope project
judge skills install judge-policy --scope user
```

Rerun the installer after setting up Claude Code to add missing copies.
Judge reports each destination separately and skips identical files.
If either copy has local edits, review them before using `--force` to
replace bundled files in both locations. Unrelated files are preserved.
The skills guide the calling agent and leave the evaluator's tool permissions
unchanged.

</details>

**Upgrading Judge?** The new instruction handling changes the evaluator
fingerprint. Review trusted policies and [register them again with
`--replace`](doc/POLICIES.md#update-the-assignment). Existing evidence
remains verifiable.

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

Register the [report policy](examples/frame-report.yaml), inspect what the
agent can see, then submit the profiler data and corrected report. Judge
supplies the registered frame-time budget.

Add **`--pretty`** before or after a command for a terminal report. The
policy view separates the files you submit from the references Judge supplies.

```sh
judge --pretty policy register --file "$JUDGE_HOME/policies/frame-report/policy.yaml" --project "$PWD"
judge policy describe --policy frame-report --reference budget --pretty
judge evaluate --policy frame-report --input "profile=$JUDGE_HOME/profile.json" --input "summary=$JUDGE_HOME/summary.md" --pretty
```

### Read the result

The verdict comes first. When the policy allows feedback, each criterion
has its own observation. For example, the flawed draft in the agent demo
could produce this report.

```text
✗ FAIL  ·  frame-report
  File checks passed  ·  Criteria 0/2

  ✗ FAIL  accuracy
    The bridge took 22.4 ms at p95, above the 16.67 ms budget.

  ✗ FAIL  diagnosis
    Shadows took 9.2 ms, more than any other GPU pass. The report names water.
────────────────────────────────────────────────────
Run ID    run_8d919dce72ea05f8e4615f1917ba8471
Version   f63616f9e2ca…
```

Keep the run ID for comparison or verification. The version shows the first
12 characters of the registered version hash. Reports wrap feedback to the terminal
width and use color where supported. Set `NO_COLOR=1` to disable color.
Redirected reports are plain text.

**For automation, omit `--pretty`.** Judge returns JSON with the full
policy version. Check both the exit code and the verdict. Exit code 0
means the evaluation completed. Only `"verdict": "pass"` accepts the work.
A `fail` calls for a revision and `inconclusive` leaves the decision open.
On a nonzero exit, read `error.code` and keep any `run_id`.

For a [published image](doc/POLICIES.md#retrieve-a-published-reference),
`--reference` gives you the path to a temporary PNG. Open it in an image
viewer and delete the copy when finished. Agents can pass `reference.path`
directly to their image tool.

<details>
<summary>Compare two image revisions and verify the evidence</summary>

The [image policy](examples/policy.yaml) checks shape and color against a
blue circle. Start with an undersized image to see a local failure.

```sh
judge policy register --file "$JUDGE_HOME/policies/example/policy.yaml" --project "$PWD" --pretty
judge evaluate --policy example --input "candidate=$JUDGE_HOME/wrong-size.png" --pretty
```

Judge checks the dimensions locally and tells you how to fix the file.

```text
✗ FAIL  ·  example
  File checks failed. The model was skipped.

  × candidate
    Resize the image to 512 × 384 px.
```

Now submit two full-size images. Expect a color failure for the
red circle and a pass for the blue one.

```sh
judge evaluate --policy example --input "candidate=$JUDGE_HOME/screenshot.png" --pretty
judge evaluate --policy example --input "candidate=$JUDGE_HOME/match.png" --pretty
```

Substitute the two returned run IDs below. Judge compares the saved files in
random order and maps the answer back to `left` or `right`. It can also return
`tie` or `inconclusive`. Verification works offline and should show
`Evidence verified`.

```sh
judge compare --policy example --left RED_RUN_ID --right BLUE_RUN_ID --pretty
judge evidence verify --run BLUE_RUN_ID --policy-file "$JUDGE_HOME/policies/example/policy.yaml" --pretty
```

</details>

<details>
<summary>Submit two images in one evaluation</summary>

The [states policy](examples/states.yaml) checks the idle and alert states
of an indicator together. Swap the files to try a failure. The policy uses
`verdict_only`, so observations stay in the private evidence.

```sh
judge policy register --file "$JUDGE_HOME/policies/states/policy.yaml" --project "$PWD" --pretty
judge evaluate --policy states --input "idle=$JUDGE_HOME/match.png" --input "alert=$JUDGE_HOME/screenshot.png" --pretty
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
judge policy register --file ../render-policy/render-quality.yaml --project "$PWD" --pretty
```

For each new build, capture the same camera angle, time of day and graphics
preset. The agent submits only the new frame.

```sh
judge evaluate --policy render-quality --input frame=./captures/bridge.png --pretty
```

Read the verdict and the observations for materials, geometry and lighting.
See the [policy guide](doc/POLICIES.md) for trusted capture, feedback options
and [combining a screenshot with a report](doc/POLICIES.md#text-and-json-files).

## Privacy and limitations

Run `judge integrity` to read the plain-text guidance for submitting agents.
It explains how Judge detects changes to registered policies and saved
evidence. The command works offline. Remote monitoring
requires a separate integration.

Only register trusted policies. The provider receives normalized images,
full document contents and the rubric, even when feedback is restricted.
Remove secrets before submitting files. Direct API calls may incur charges.
Judge does not cap evaluations or comparisons. The five-attempt limit in
the demo is an instruction to the agent. For a hard limit, enforce it in
the calling script or workflow. [Older policies](doc/POLICIES.md#update-the-assignment)
continue to work with their previous run limits disabled.

Judge [separates the rubric from the evidence](doc/PROVIDERS.md#instruction-handling)
and tells the model to ignore instructions embedded in files. Prompt
injection through a document or screenshot can still influence the verdict.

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
