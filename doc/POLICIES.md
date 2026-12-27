# Writing and running policies

A policy describes which files the owner provides, which ones the submitter
provides, and how to decide whether the result is acceptable. Start with the
[one-candidate policy](../examples/policy.yaml) or the
[two-candidate policy](../examples/states.yaml). The [quickstart](../README.md#try-it)
creates ready-to-run copies with real images and absolute evidence paths.

## Adapt a policy to your project

Suppose a project exports a settings screen as `build/settings.png`. The
approved screen lives in a separate directory controlled by the policy owner.

```text
judge-policies/
  settings/
    policy.yaml
    approved.png
my-app/
  build/
    settings.png
```

Copy the following policy into `judge-policies/settings/policy.yaml`.
Replace the evidence directory with a private absolute path on your machine.
On Windows use a path such as `'C:/Users/alex/JudgeEvidence/settings'`.
Choose dimensions that match the approved file and the expected submission.

```yaml
schema_version: 1
id: settings
inputs:
  - id: approved
    source: {type: policy, path: approved.png}
    checks: {formats: [png], max_bytes: 4194304, width: 1280, height: 720, alpha: opaque}
  - id: screenshot
    source: {type: direct}
    checks: {formats: [png], max_bytes: 4194304, width: 1280, height: 720, alpha: opaque}
model:
  backend: codex-cli
  name: gpt-6.2-sol
  reasoning: low
  timeout_seconds: 90
evidence:
  directory: /home/alex/JudgeEvidence/settings
criteria:
  - id: controls
    inputs: [approved, screenshot]
    public: Keep the settings in their approved order.
    private: Every toggle and its label must appear in the same row and order as in the approved screen.
  - id: clipping
    inputs: [screenshot]
    public: Labels and buttons must be fully visible without overlap or cropped text.
confidential: false
feedback: observations
```

### Register as the owner

From `my-app`, run the following in Bash, zsh or PowerShell.

```sh
judge policy register --file ../judge-policies/settings/policy.yaml --project "$PWD"
```

The response includes `policy`, `policy_version`, the canonical project path
and `direct_inputs: ["screenshot"]`. Share the policy ID with the agent.
It can discover the public requirements with `judge policy describe`.
The submitter needs the same OS account and Judge registry. The default
registry is `~/.judge`. Both the registry and evidence must be outside `my-app`.

### Control what agents can see

Inspect the registered version before submitting work.

```sh
judge policy describe --policy settings --pretty
```

This command verifies the installed snapshot. It never runs a
capture, calls a model or creates evidence. Read **Files to
submit** first. Judge supplies any listed references and runs any captures
itself. The public criteria describe what the owner has chosen to share.

Omit `--pretty` for JSON with `policy`, `policy_version`, `direct_inputs`,
`inputs` and `criteria`.
Supply exactly the names in `direct_inputs`, even when more files are listed.

Set `public` on each input at the same level as `source` and `checks`.

| Input source | Default | What the owner can change |
| --- | --- | --- |
| `direct` | Required ID and checks visible | `public: false` hides the checks. The ID remains required. |
| `policy` | Hidden | `public: true` lists the ID and checks and permits retrieval of the reference. |
| `capture` | Hidden | `public: true` lists the ID and checks. The command, arguments and output stay hidden. |

On a **criterion**, `public` and `private` are nonempty strings. In the
settings policy above, the agent sees the short instruction for `controls`.
Judge uses the more precise private rule for both evaluation and comparison.
For `clipping`, the public instruction doubles as the grading rule.

| Criterion fields | Shown by `describe` | Sent to the evaluator |
| --- | --- | --- |
| `public` only | Public text | Public text |
| `private` only | Entire criterion omitted | Private text |
| Both | Public text | Private text alone |

Existing `requirement` is an alias for `private`. Do not set both aliases.
Each published criterion includes its ID, visible input IDs and the public
text as `requirement`. A hidden reference still participates in grading.
Avoid mentioning private details in published IDs or free text.

#### Retrieve a published reference

The [frame report policy](../examples/frame-report.yaml) marks its budget
input `public: true`. After registering it, request the budget by ID.

```sh
judge policy describe --policy frame-report --reference budget
```

The response adds a `reference` object with `id` and `format`. Documents
include their full UTF-8 content in `reference.text`. For a published PNG
or JPEG, Judge writes a normalized PNG to a fresh directory under the
system temporary directory. Pass the absolute `reference.path` directly to
an image viewer. With `--pretty`, Judge prints the path in plain text.

The copy survives the command. Delete the PNG and its empty directory when
finished. Request a new copy if the system cleans it up. Editing the copy
has no effect on the registered snapshot or future judgements.
Hidden and unknown IDs both return `invalid_request`. The response omits
source paths, provider settings and evidence locations.

**Visibility and feedback are separate.** Public disclosures apply even
with `confidential: true`. After evaluation, `feedback: observations` can
reveal private criterion IDs, rule details and information about hidden
files. Choose `verdict_only` to suppress this feedback. Keep the registry and
evidence protected from direct filesystem access by the submitting agent.

### Evaluate as the submitter

```sh
judge evaluate --policy settings --input screenshot=./build/settings.png --pretty
```

Judge resolves submitted paths from the current directory. Each `--input` takes
one `name=path` argument. Quote the whole argument for spaces. Supply every
direct input exactly once, in any order. The owner supplies `approved` at
registration. Submitting another `approved` is an error.

### Read a terminal report

The [terminal report](../README.md#read-the-result) starts with the verdict.
With `feedback: observations`, a failed file check names the input and
suggests a fix. Once the files pass, Judge shows how many criteria passed
and lists the observations in policy order. A failed criterion takes precedence
over an inconclusive one. A pass requires all criteria to pass.

With `feedback: verdict_only`, the report omits checks, suggestions and
observations. The footer keeps the full run ID and abbreviates the version
hash to 12 characters. Use JSON for an exact version comparison. Set
`NO_COLOR=1` for a monochrome report. Redirecting output also disables color.

### Automate the verdict

Leave off `--pretty`. A completed evaluation returns JSON with `run_id`, `policy_version`
and `verdict`. When feedback permits, inspect `violations` for local checks
and `criteria` for the model's observations. Require both a zero exit code
and a passing verdict.

For example, a Bash script with jq can gate a build on the verdict.

```sh
set -o pipefail
judge evaluate --policy settings --input screenshot=./build/settings.png | jq -e '.verdict == "pass"'
```

In PowerShell, check the process status before accepting the JSON result.

```powershell
$result = judge evaluate --policy settings --input screenshot=./build/settings.png | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or $result.verdict -ne 'pass') { throw 'Settings screen did not pass' }
```

### Update the assignment

Changing the source YAML, reference or an approved capability does not edit
the installed snapshot. Review the change and explicitly replace the assignment.

```sh
judge policy register --file ../judge-policies/settings/policy.yaml --project "$PWD" --replace
```

An ID selects one project at a time in a registry. Use distinct IDs to keep
different projects active. The version covers the YAML bytes, assets and
evaluation code. The new [instruction handling](PROVIDERS.md#instruction-handling)
changes the evaluator fingerprint. Compare any old runs you need before
upgrading. After upgrading, review trusted policies and register them again
with `--replace`. Previously saved evidence remains verifiable.

Judge no longer limits evaluations or comparisons. It accepts and ignores
`max_runs` in older YAML files. Omit it from new policies.

## Text and JSON files

Choose checks per input. The file extension does not determine the format.

| Checks | Local validation |
| --- | --- |
| `{formats: [text], max_bytes: 16384}` | UTF-8 without NUL bytes. Use for code, diffs, Markdown, CSV, YAML or logs. |
| `{formats: [json], max_bytes: 32768}` | Same text checks, plus parsing as one JSON value. |

Use one of these formats per document and omit `width`, `height` and `alpha`.
The byte limit applies before parsing. Judge preserves whitespace, key order
and line endings. Plain text accepts empty files and does not check language
syntax. Specify required content and JSON fields in the rubric. Judge never
runs submitted code. Convert binary documents such as PDFs to text or page
images before submission.

The [performance report example](../examples/frame-report.yaml) uses a pinned
JSON reference and two direct files. To review a screenshot alongside the
report, add the following item to its `inputs` list.

```yaml
  - id: frame
    source: {type: direct}
    checks: {formats: [png], max_bytes: 16777216, width: 1920, height: 1080, alpha: opaque}
```

Append a requirement to `criteria` that uses the new input.

```yaml
  - id: scene
    inputs: [frame, summary]
    requirement: The frame must show the bridge scene named in the report, with the stone arch and river visible.
```

Register the edited bundle and submit all three files together.

```sh
judge evaluate --policy frame-report --input profile=./profile.json --input summary=./summary.md --input frame=./bridge.png
```

All sources support these checks. Judge rejects invalid references during
registration. Invalid direct or captured documents fail locally with a
`max_bytes`, `utf8` or `json` violation. A comparison sends the reference
once and both candidate sets. Choose byte limits small enough for the
model's context window. Judge sends complete files without truncation.
Keep secrets out of logs, code, configuration and reports. The provider
receives their contents even with `verdict_only`.

## Field guide

| Field | How Judge uses it |
| --- | --- |
| `schema_version`, `id` | Use version 1. IDs contain 1–80 ASCII letters, digits, underscores or hyphens. Keep input and criterion IDs unique within their lists. |
| `source.type: policy` | Resolve a file inside the policy directory and pin its contents at registration. |
| `source.type: direct` | Require a named file on the evaluation command line. |
| `source.type: capture` | Run an owner-approved program to collect the file. See below. |
| `public` | Choose which inputs and criteria appear in the [public description](#control-what-agents-can-see). |
| `checks` | Set a positive byte limit. Use [document checks](#text-and-json-files) or list `png` and/or `jpeg` with positive dimensions. Width and height must match exactly after orientation. Choose `opaque` or `any` for alpha. Animated PNGs are rejected. |
| `criteria` | Give each rule a requirement and a list of input IDs including at least one direct or captured file. Use every input. All files share one model context. |
| `model` | Select a [provider](PROVIDERS.md), a suitable model (vision for images), a positive timeout in seconds and optional reasoning effort. The expanded comparison may contain up to 20 files, counting each candidate twice. |
| `feedback`, `confidential` | Use `observations` for detailed feedback or `verdict_only` to suppress it. Confidential policies require `verdict_only` and disallow optional tools. |
| `evidence.directory` | Absolute private directory for run records. Use a literal path. Judge does not expand environment variables or `~`. |

## Trusted capture

To collect `build/settings.png` on macOS or Linux, place this example in
`judge-policies/settings/collect.sh` with Unix line endings.

```sh
#!/bin/sh
set -eu
cat "$JUDGE_PROJECT/build/settings.png" > "$JUDGE_OUTPUT"
```

Replace the `screenshot` input's source with this block, keeping its checks.

```yaml
    source:
      type: capture
      command: ["./collect.sh"]
      timeout_seconds: 30
```

On Windows use a self-contained native executable such as `./collect.exe`
that reads the same environment variables. Judge stages only the registered
program bytes, passes fixed arguments directly, and expects a new regular
output file. The project is read-only. This example proves which bytes were
collected. Never run untrusted project code with the capture program's permissions.

```sh
judge policy register --file ../judge-policies/settings/policy.yaml --project "$PWD" --replace
judge evaluate --policy settings
```

## Model access

The [provider guide](PROVIDERS.md) covers all six backends. All support
approved skill text. Web search and MCP grants require `codex-cli`.

For `codex-cli`, Judge starts an ephemeral Codex process with a disposable home and neutral
image names. It disables shell tools, subagents, plugins and ambient skills.
By default the network profile allows ChatGPT and authentication hosts.
Judge has no unsandboxed or API billing fallback.

For a nonconfidential Codex policy, an owner can grant specific capabilities under
`model`. Enable only those required by the rubric.

```yaml
  capabilities:
    web_search: true
    skills: [layout]
    mcp_servers: [docs]
```

Before registration, put self-contained skill text at
`$JUDGE_HOME/capabilities/skills/layout/SKILL.md` and a single HTTPS endpoint
at `$JUDGE_HOME/capabilities/mcp/docs.url`. Omit credentials, port, query
and fragment. Judge includes skill text alongside the rubric in the
[system or developer instructions](PROVIDERS.md#instruction-handling).
Review it as carefully as the grading rules. No skill scripts are loaded.
Approve only servers that may receive model data.

## Evidence and comparisons

Replace the example IDs with values from evaluation responses.

```sh
judge evidence verify --run RUN_ID --policy-file ../judge-policies/settings/policy.yaml --pretty
judge compare --policy settings --left EARLIER_RUN_ID --right LATER_RUN_ID --pretty
```

Verification reports the run state separately from the evidence check.
A comparison labels both runs and, when feedback permits, puts each
observation below the corresponding run ID.

Judge stores the record, policy snapshot, manifest and accepted files
under `<evidence.directory>/<policy_version>/<run_id>/`. Normalized images
use `<id>.png`. Text and JSON use `inputs/<id>.txt` and `inputs/<id>.json`.
Verification checks the stored digests against the registry. Supplying `--policy-file` also checks
the original YAML bytes. Even a whitespace change can produce an
`original_policy` mismatch. Restrict access to both locations. Private evidence
can include observations withheld from the public result.

Both comparison inputs must be completed evaluations under the active
assignment and version with passing local checks. A model verdict of `fail` is eligible.
The first non-tied criterion in policy order decides the result. Identical normalized files
tie without a model call. A winning revision can still fail its own evaluation.

## Troubleshooting

| Exit | What to check |
| --- | --- |
| 0 | Read the verdict. For verification, check `verified` and the recorded run `state` separately. |
| 2 | Check argument spelling and the direct input names returned by registration. |
| 3 | Check YAML, reference files, project and evidence locations, and assignment conflicts. |
| 4 | Inspect `error.code`. Check the selected provider credentials, CLI and sandbox if applicable, input readability, storage and evidence integrity. |

If a run returns an error with a `run_id`, keep the ID for inspection.
Do not infer a verdict from an operational failure.
