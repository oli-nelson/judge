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

- **Set the standard once.** Register a [policy](examples/render-quality.yaml)
  with an approved screenshot, a performance budget or other reference files.
  Every revision gets the same criteria, even when a different agent takes over.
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

Suppose you’re building a game. The terrain renderer draws the valley, but
the mountains look flat and every pine is a triangle. How do you tell an
agent when the scene looks good enough?

| Starter renderer | One possible result |
| --- | --- |
| ![Flat bands of snow and rock above a river lined with triangular pines.](doc/images/terrain-start.png) | ![The same valley with sunlit rock faces, layered pines, meadow grass and distant haze.](doc/images/terrain-example.png) |

Give Judge **four reference images and one policy**. The agent submits a
single frame. Judge checks each feature against its own reference. All
four checks must pass, so a sunset can’t make up for a forest of triangles.

| Terrain | Trees | Grass | Lighting |
| --- | --- | --- | --- |
| ![Rocky ridges with uneven snow cover.](examples/terrain/terrain.png) | ![Pines with layered branches.](examples/terrain/trees.png) | ![Clumps of grass in a meadow.](examples/terrain/grass.png) | ![Warm sunlight and hazy distant peaks.](examples/terrain/lighting.png) |

### Build a policy with an agent

[Install Judge and its skills](#install), then open this repository in an
agent that can take browser screenshots. Ask it to adapt the [sample
policy](examples/terrain/policy.yaml).

```text
$judge-policy Adapt examples/terrain/policy.yaml for my game. Keep the
terrain-quality ID and the four public references. Compare the submitted
frame with each reference separately. Match the quality of the materials,
vegetation and light while allowing different camera angles and layouts.
Publish the goals, keep detailed checks private and enable observations.

Copy the four PNGs and the policy to ../terrain-review/. Set an absolute
evidence path outside the project. Show me the draft and leave registration
to me.
```

Review the criteria, model and evidence directory. Register the policy
from the repository root to lock in the references for every attempt.

```sh
judge policy register --file ../terrain-review/policy.yaml --project "$PWD"
```

### Improve the renderer until Judge passes the frame

Start a fresh agent session in the same checkout with the same registry.
The [starter renderer](examples/terrain/index.html) runs in a browser
without a game engine or build step.

```text
$judge-submit Improve the terrain renderer in examples/terrain/index.html
using the terrain-quality policy. Run this command and open the image
at reference.path. Repeat for trees, grass and lighting.

judge policy describe --policy terrain-quality --reference terrain

Before editing, capture the canvas at 960×540 as frame.png and submit
frame=./frame.png. On fail, use the observations to improve the rendering
code. Keep the camera and height map fixed. Never draw the reference
images into the scene or edit the screenshot.

Reload, capture a fresh frame and resubmit after each change. Stop on
pass and return the code changes, final frame and run ID. Allow five
evaluations total. On error, inconclusive or five failures, stop and
explain what still needs work.
```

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

You can also use Judge directly from the command line. This example checks
a game performance report against profiler data and a frame-time budget.
It uses Codex CLI by default.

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

### Check a performance report

Register the [report policy](examples/frame-report.yaml), inspect what the
agent can see, then submit the [profiler data](examples/profile.json) and
[sample report](examples/summary.md). Judge supplies the registered
[frame-time budget](examples/budget.json).

Add **`--pretty`** before or after a command for a terminal report. The
policy view separates the files you submit from the references Judge supplies.

```sh
judge --pretty policy register --file "$JUDGE_HOME/policies/frame-report/policy.yaml" --project "$PWD"
judge policy describe --policy frame-report --reference budget --pretty
judge evaluate --policy frame-report --input "profile=$JUDGE_HOME/profile.json" --input "summary=$JUDGE_HOME/summary.md" --pretty
```

### Read the result

The verdict comes first. When the policy allows feedback, each criterion
has its own observation. For example, if you change the report to claim
the scene is within budget and blame water for the slowdown, you might see
this feedback.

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
