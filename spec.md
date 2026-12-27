# Judge

Draft product specification · v0.1

Judge is a Rust command-line tool that lets an agent check its work against
a user-defined policy. The user controls what counts as success, where the
evidence comes from, and which model evaluates it. The agent can change its
work and request a verdict.

An agent implementing a UI can submit screenshots after each change or let
Judge capture them. Judge checks the files against the policy, compares them
with the supplied references and reports any remaining discrepancies. The
agent can also ask whether the new revision improves on an earlier one.

## 1. Decisions Judge makes

| Question | Command | Possible verdicts |
| --- | --- | --- |
| Does this candidate meet the target? | `evaluate` | `pass`, `fail`, `inconclusive` |
| Which candidate is closer to the target? | `compare` | `left`, `right`, `tie`, `inconclusive` |

A comparison winner can still fail the acceptance criteria. A tie means the
judge found no meaningful difference under the rubric. An inconclusive
verdict means the available evidence does not support a decision. A technical
error produces no verdict.

**Only an explicit pass accepts a candidate.** A pass applies to the evidence
Judge evaluated. For example, one screenshot can establish visual similarity
in one state. It cannot establish that the buttons work.

### First release

- Standalone Rust CLI with an in-process evaluator and no background service.
- Mix named PNG, JPEG, UTF-8 text and JSON files. Each comes from an installed
  policy asset, a direct submission or a trusted capture command.
- Per-file checks, absolute evaluation and blind comparison of whole submissions.
- Policy-selected sandboxed CLI or direct API model backend.
- Policy-defined evidence storage with policy and file hashes for every run.
- Bundled skills for writing policies and submitting work to Judge.

Ranking, additional binary formats and independent final review
are later extensions. Judge does not edit the project or revert changes.

## 2. Example session

The user registers a policy called `settings-screen` and grants the agent
access to it. The policy supplies a reference named `target`. The
agent supplies the image named `screen`. One evaluation compares these two
files. The agent never needs the reference path.

```sh
judge evaluate --policy settings-screen --input screen=./before.png
judge evaluate --policy settings-screen --input screen=./after.png
judge compare --policy settings-screen --left run_01 --right run_02
```

Repeat `--input NAME=PATH` for every direct input. A policy can cover several
states in one evaluation or collect all its candidates through capture.

```sh
judge evaluate --policy theme-pair --input light=./light.png --input dark=./dark.png
judge evaluate --policy captured-settings
```

Operational commands default to one JSON object on stdout. The global
`--pretty` flag renders public results and errors as a terminal report.
It preserves feedback restrictions, evidence and exit codes. Diagnostics go to
stderr. The CLI waits for a result. The examples below use short run IDs for
readability. Real IDs must be opaque and unique.

`judge integrity` prints plain-text guidance for submitting agents and exits
successfully. It explains policy hashes, evidence review and how to handle
disputed criteria. It needs no registry, credentials or network.
Remote review depends on the surrounding project.

### Evaluation result

```json
{
  "schema_version": 1,
  "run_id": "run_02",
  "policy": "settings-screen",
  "policy_version": "v3",
  "operation": "evaluate",
  "verdict": "fail",
  "checks": "pass",
  "criteria": [
    {
      "id": "layout",
      "verdict": "fail",
      "observation": "The Save button is below the form. In the reference it is aligned with the title."
    },
    {
      "id": "content",
      "verdict": "pass"
    }
  ]
}
```

### Comparison result

```json
{
  "schema_version": 1,
  "run_id": "run_03",
  "policy": "settings-screen",
  "policy_version": "v3",
  "operation": "compare",
  "left": "run_01",
  "right": "run_02",
  "verdict": "right",
  "criterion": "content",
  "observations": {
    "left": "The notification toggle is missing.",
    "right": "The notification toggle matches the reference."
  }
}
```

Here the revisions tied on layout. The agent should keep the second revision and
continue working on the button. The agent owns the association between each
run ID and its project revision.

## 3. Policy

The owner registers a YAML policy and its assets locally. An assignment binds
the current OS account and policy ID to one project root and a pinned policy
version. Reject ambiguous bindings. To use the same policy
for two concurrent projects under one account, register distinct policy IDs.
Submission commands accept a registered ID and cannot override the project,
policy fields, instructions or model settings.

```yaml
schema_version: 1
id: settings-screen
inputs:
  - id: target
    source: {type: policy, path: assets/settings.png}
    checks: {formats: [png], max_bytes: 8388608, width: 1440, height: 900, alpha: opaque}
  - id: screen
    source: {type: direct}
    checks: {formats: [png, jpeg], max_bytes: 8388608, width: 1440, height: 900, alpha: opaque}

model:
  backend: codex-cli
  name: example-vision-model
  reasoning: high
  timeout_seconds: 120
  capabilities:
    mcp_servers: []
    skills: []
    web_search: false

evidence:
  directory: /var/lib/judge/evidence/settings-screen

criteria:
  - id: layout
    inputs: [target, screen]
    requirement: >-
      Match the reference's grouping, alignment and placement of controls.
      Ignore minor font rasterization differences.
  - id: content
    inputs: [target, screen]
    requirement: >-
      Show every label and control from the reference with the same text
      and selected state. No additional dialogs or overlays are visible.

confidential: false
feedback: observations
```

Replace `example-vision-model` with a supported model. To collect `screen`
from a trusted script instead, replace only its `source` mapping with this one.

```yaml
source:
  type: capture
  command: ["./scripts/capture-settings", "--theme", "light"]
  timeout_seconds: 30
```

| Field | Contract |
| --- | --- |
| `schema_version`, `id` | Version 1 and a unique registered name. |
| `inputs` | Ordered list of files with unique IDs. At least one must come from direct submission or capture. |
| `source` | `policy` requires a path under the installed policy directory. `direct` takes no options. `capture` requires an argument vector and positive timeout. |
| `checks` | Positive `max_bytes` and one format family. Images require a nonempty subset of `png` and `jpeg`, exact positive pixel dimensions and `alpha` of `opaque` or `any`. Documents use `formats: [text]` or `formats: [json]` without image fields. |
| `model` | Backend, model name, reasoning setting, positive timeout and optional capabilities. Omitted capabilities default to the disabled values shown above. |
| `evidence.directory` | Absolute directory under an owner-approved storage root, outside the project and the model sandbox. |
| `criteria` | Ordered, nonempty list of unique IDs, input IDs and plain-language requirements. Every criterion is required for acceptance. Earlier criteria have priority in comparisons. |
| `confidential` | Required boolean. When true, require `verdict_only`, empty MCP and skill lists, and web search disabled. |
| `feedback` | `observations` permits disclosure of model-visible material. `verdict_only` suppresses criteria, observations and check details. |

Judge imposes no limit on the number of evaluations or comparisons. Accept
and ignore the legacy `max_runs` field. Preserve the original YAML bytes
for integrity checks, version identity and evidence verification.

Policy files are references. Direct and captured files are candidates.
Each criterion must reference known inputs including at least one candidate.
Every file must be used. The policy can pair a different reference with each
candidate, reuse one reference across criteria, or judge candidates against
text alone. Each input must resolve to exactly one file. Reject missing,
duplicate, unknown or non-direct submission IDs before reserving a run.
Bind files by ID regardless of argument order. Use policy order when preparing
model input.

At registration, reject unknown or duplicate keys, missing required fields,
invalid assets, unsupported settings and inaccessible evidence directories.
Validate policy files against their own checks. Verify that the backend can
accept the full file count for comparison, including both candidate sets.
Reject conflicting confidentiality settings. Registration requires owner
approval to send the rubric and normalized inputs to the model provider and
to share data with any destinations reachable through enabled tools. If that
transfer is unacceptable, do not register the policy. Pin the version as
described in section 7. Submission commands cannot change versions.

## 4. Trust and input acquisition

Judge v0.1 runs as the invoking OS user. Keep policies, the registry and
evidence outside the agent's working tree. The submission interface limits
what a caller can request. The sandbox separately restricts the model process.

**Same-account limitation.** Agents sharing an OS account share its filesystem
permissions. If they can access Judge's local files directly, they may
read private evidence or change policies, hashes or ledger entries.
Use external filesystem restrictions when those files must be protected.
Feedback filtering applies to command output only. A local service under a
separate account could enforce a stronger boundary in a future release.

| Actor | Controls |
| --- | --- |
| User | Policy, assets, trusted scripts, backend capabilities, evidence location and assignment. |
| Agent | Project changes, when to submit, direct input when permitted, and which eligible runs to compare. |
| Evaluator | Authorization, evidence collection, validation, model requests, verdict calculation and record keeping. |
| Model | Criterion judgements and observations. Only explicitly enabled capabilities, with no project access. |

### Submission contract

The owner gives the agent a policy ID. The agent can inspect the public
contract without access to the original policy file.

```sh
judge policy describe --policy frame-report
judge policy describe --policy frame-report --reference budget
```

Verify the registered assignment, policy, manifest and assets before returning
anything. Do not run captures, call the model, reserve a run or write evidence.
Return the schema version, policy ID and version, required `direct_inputs`,
visible `inputs` and published `criteria`. Omit internal paths, commands,
provider configuration, capabilities and previous results.

- Always list direct input IDs. Show their checks unless `public: false`.
- Hide policy and capture inputs unless the input has `public: true`. For
  published inputs, show the ID, source type and checks. Only published
  policy inputs permit retrieval of content.
- For each criterion, allow nonempty `public` and/or `private` text. Accept
  `requirement` as a legacy alias for `private` and reject both aliases
  together. Describe only criteria with public text, returning that text
  as `requirement`, the criterion ID and only visible input IDs.
- Grade with the complete private rule if present, otherwise the public
  rule. Preserve all criterion inputs for evaluation and comparison.
  Visibility controls description independently of result feedback.

### Policy files

Resolve each `policy` input from the pinned version. Verify its bytes
before use. The agent cannot replace these files during submission.
Only `--reference ID` adds a `reference` object containing the requested
published input's ID and format. Return full documents as `text`. For images,
save a normalized PNG in a fresh system temporary directory and return its
absolute `path` and viewing instructions. The copy must remain available after
the command exits and be independent of the registry. Return the same
invalid-request error for unknown, hidden, direct
and capture IDs. The evaluator receives all required files regardless of
their visibility.

### Direct submission

The CLI reads the local file and submits its bytes. The evaluator never opens
a caller-supplied path. It takes one snapshot and uses that snapshot throughout
the run. Direct submission grades the supplied file regardless of how the
agent produced it.

### Trusted capture

Run once per capture input. Direct files for other IDs remain valid.

1. Reject overrides for the capture ID, command, arguments or environment.
   Resolve the capture program from the installed policy directory.
2. Create a fresh output directory and set `JUDGE_OUTPUT` to an unused file
   path inside it. Launch the configured argument vector directly with a
   controlled environment and the policy directory as its working directory.
3. Set `JUDGE_PROJECT` to the canonical project root from the assignment.
   Ignore the caller's working directory and inherited project variables.
   The script uses this root, prepares the expected state,
   collects one file and writes it to `JUDGE_OUTPUT`. It exits zero on
   success. Capture stdout and stderr never enter the model prompt.
4. Enforce the timeout, require a regular output file, reject links and stale
   output, snapshot the bytes and clean up the temporary directory.

Keep the application under test isolated from the capture program's output,
the policy store and evaluator credentials. Running agent-written code with
the evaluator's privileges would defeat this separation. The policy owner
should fix the viewport, fonts, test data, theme and animation state where
possible.

Capture gives the user control over how evidence is collected. An application
could still display a static copy of the target. Where functionality matters,
use separate interaction tests or capture additional states.

## 5. Rust implementation and model backends

Implement the `judge` executable, evaluator, policy validation, evidence
handling and backend adapters in Rust. Keep the evaluator independent of
CLI parsing and the model vendor. Use a Rust trait with two operations.

```rust
trait ModelBackend {
    fn validate(&self, config: &ModelConfig, inputs: &InputPlan)
        -> Result<(), BackendError>;
    fn judge(&self, request: &JudgementRequest)
        -> Result<JudgementResponse, BackendError>;
}
```

- `validate` checks the selected backend version, model, reasoning level,
  modality, input limits and ability to enforce requested restrictions.
- `judge` receives the validated settings, operation, ordered criteria,
  labeled files and required response schema. It returns per-criterion
  judgements and execution metadata or a typed error.
- The evaluator owns authorization, validation of returned judgements,
  verdict calculation, evidence storage and feedback filtering. Adapters
  never choose a fallback model, relax permissions or compute acceptance.
- Keep secrets outside policy files, evidence and command arguments.

### Codex CLI

With `codex-cli`, each model call gets
a new noninteractive, ephemeral Codex CLI instance.
Pin a tested executable version. Use the [Codex CLI reference](https://developers.openai.com/codex/cli/reference/)
and [configuration reference](https://developers.openai.com/codex/config-reference/)
to map settings for that version. Verify effective restrictions before
submitting evidence. Reject unsupported configurations with
`backend_unsupported` rather than running with weaker isolation.

1. Launch the trusted binary directly in a fresh OS sandbox with a disposable
   home, configuration and working directory. Provision only the authentication
   needed for the owner's selected Codex subscription.
   Never resume a session or inherit caller settings, instructions, hooks,
   plugins, credentials, history or project files.
2. Stage only normalized inputs under neutral names, read-only. Supply the
   rubric and response schema through evaluator-controlled channels. Keep
   evidence storage, policy paths and capture scripts outside the sandbox.
3. Disable shell execution, arbitrary file access, subagents, MCP, skill
   discovery and invocation, and both cached and live web search by default.
   Restrict network access to the model service and required authentication.
4. A nonconfidential policy may independently allow named MCP servers,
   named skills and web search. Resolve names against the owner's registry. Expose only
   the named resources and the narrowly required connectivity. Enabling one
   capability grants no others. Reject unknown names or unenforceable grants.
   Never load the submitting agent's skills automatically.
5. Collect only the final structured response and bounded execution metadata.
   On exit, timeout or cancellation, terminate child processes and discard
   the sandbox and session data. A timeout, nonzero process exit or malformed
   response is an error. Ephemeral local execution makes no promise about
   provider-side retention.

### Alternatives considered

The primary reason to start with Codex CLI is to use the owner's existing
subscription for judgements and avoid separately billed API requests. This
choice adds process startup time, sandbox maintenance and version-specific
checks for image delivery and tool restrictions. If subscription authentication
is unavailable, return an error without switching to API billing.

### Additional adapters

The [provider guide](doc/PROVIDERS.md) defines the supported backend IDs,
credentials and capability matrix. The registered policy chooses the backend
for both operations. Registration validates local settings without making
a live request. Never select another provider on failure.

- `openai-api`, `anthropic-api` and `google-api` send text, optional ordered PNG
  attachments and a response schema to fixed HTTPS endpoints using provider-specific keys.
- `claude-code` and `gemini-cli` use the Codex sandbox with a disposable home
  and provider-specific login. Pin the launcher digest at registration.
- Additional adapters support approved skill text. Reject requests for web
  search or MCP until those adapters can enforce the same restrictions.

## 6. Evaluation rules

### Common request handling

Separate trusted instructions from untrusted evidence before invoking any
backend. For both operations, put Judge's role, task, prompt injection
defenses, effective grading rules and approved skill text in the provider's
system or developer channel. Send input labels, documents and attachments
as user content, including references and captures. Use native schema
constraints where available. Otherwise include the schema with the trusted
instructions. Keep rubric text out of CLI arguments. Do not retry with a
combined user prompt.

Authorize the caller and verify the pinned policy before using its settings.
Validate arguments and comparison IDs before reserving a run. Create a durable
`pending` record in the local registry before doing capture or model work
(section 7). Preserve a separate record for every attempt, including failed
checks, timeouts and provider errors. Do not retry automatically in v0.1.

### Deterministic checks

Enforce the byte limit before decoding. For `text`, require UTF-8 without
NUL bytes. For `json`, also parse a single JSON value. Preserve the original
document bytes, including whitespace and line endings. Treat code, Markdown,
CSV and logs as text. Never execute submitted content.

For images enforce decoded pixel limits before allocating a full image buffer.
Identify the actual image format from the bytes and decode a single still
image. Reject corrupt or animated images. Apply orientation, check dimensions
and, for `opaque`, require every pixel to be fully opaque. Strip metadata and
use a consistent colour space and background for both the candidate and the
reference. Store the normalized image used for judging.

Any invalid candidate file fails the whole submission. Skip the model and
return `fail`. In observations mode include `checks: "fail"` and a
`violations` array with the input ID, check name,
expected value and observed value when known. Omit `criteria` when the model
did not run. Failure to acquire evidence is an operational error.

### Model evaluation

Start a fresh request with the installed rubric and all normalized files
labeled by input ID and role (reference or candidate). Do not include agent
messages, filenames, project history, prior feedback or other runs. Treat
all file contents as untrusted evidence. Encode text and JSON as string
values within the labeled input records. Number image attachments starting
at one in policy order. Never use document text as CLI arguments or paths.

Require exactly one judgement per criterion. Each judgement contains
`pass`, `fail` or `inconclusive` and may include a short observable reason.
Require a reason for failed or inconclusive criteria. Validate the response
against the expected IDs and allowed values. Judge computes the overall verdict.

1. Any failed criterion yields `fail`.
2. Otherwise, any inconclusive criterion yields `inconclusive`.
3. Otherwise, all criteria passed and the result is `pass`.

### Blind comparison

Both IDs must identify verified `completed` evaluations in the same assignment under
the same policy version with successful deterministic checks and completed
model judgements. Reject comparison IDs, missing evidence and mismatched
versions. A candidate that failed the rubric remains eligible.

Verify the saved evidence before comparing. If all normalized candidate
files match by ID, return `tie` without a model call. Otherwise randomly assign
each entire submission to A or B. Supply shared policy files once. For every
candidate ID provide both variants, keeping the same A/B mapping across
all files and criteria. Hide timestamps, run IDs, prior verdicts and which
candidate is newer. Do not recapture or reread the agent's files.

Require exactly one structured judgement per criterion. Each observation
describes only its own file set without referring to side labels. For
example, if the evaluator assigned `run_02` to A and `run_01` to B, this
internal judgement produces the public comparison in section 2.

```json
{
  "criterion": "content",
  "winner": "A",
  "observations": {
    "A": "The notification toggle matches the reference.",
    "B": "The notification toggle is missing."
  }
}
```

Validate criterion IDs, both observation fields and the winner (`A`, `B`,
`tie` or `inconclusive`). Walk the criteria in policy order, skipping ties.
The first remaining judgement decides the outcome, including an inconclusive
judgement. Map the winner and both observation fields using the same A/B
assignment. Never rewrite labels in model prose.

In observations mode return the deciding `criterion` and the mapped
`observations`. If every criterion ties, return `tie` with the single
`observation` “No meaningful difference across criteria.” For the identical
input shortcut use “All corresponding normalized files are identical.”
Suppress all three feedback fields in `verdict_only` mode.

## 7. Evidence and policy integrity

At registration, snapshot the original YAML bytes before parsing or rewriting
them. Store their [SHA-256](https://csrc.nist.gov/pubs/fips/180-4/upd1/final)
digest as `policy_sha256` (64 lowercase hexadecimal characters). Even changes
to comments or whitespace change the expected digest. Hash each installed
reference, capture script, evaluator instruction template and enabled local
skill or MCP configuration separately. Record those digests and the policy
digest in a versioned manifest. Hash the exact stored manifest bytes as
`manifest_sha256`. Keep both expected digests in a local registry separate
from the evidence directory. Register intentional edits as a new version.

Before a run, verify the installed policy and manifest against the registry,
then verify the assets. Use the same verified snapshots throughout the run.
A mismatch blocks execution with `policy_integrity_failed`. Never trust a
storage path or executable from an unverified policy.

### Run lifecycle

The local registry is authoritative. Acquire an exclusive per-run lock before
publishing the pending reservation and hold it through the final transaction.
Each run leaves `pending` exactly once.

| Final state | Condition | Result |
| --- | --- | --- |
| `completed` | Evidence committed and digest registered with a verdict. | Return the verdict, including `fail`, `tie` or `inconclusive`. |
| `failed` | A technical error prevented a verdict. | Record the error and retain available evidence. |
| `interrupted` | The process exited before finalizing its run. | Quarantine any uncommitted evidence. |

On subsequent evaluator invocations, attempt to acquire each pending run's
lock without blocking. Skip locked runs. After acquiring a lock, recheck
the state in a transaction and mark a still-pending run interrupted. Never
infer abandonment from age alone. Never promote orphaned files to a verdict
or retry the model automatically. Only completed runs can supply verdicts.

### Run record

Create an owner-readable directory under
`<evidence.directory>/<policy_version>/<run_id>/`. Reserve a unique location
before starting work. For each admitted request retain the following.

- `record.json` with run ID, assignment, policy ID and version, `policy_sha256`,
  `manifest_sha256`, operation, timestamps, checks, backend and CLI version,
  requested and effective model settings, enabled capabilities, structured
  judgements and final verdict or error. Mark skipped model calls explicitly.
- The original policy snapshot and manifest, or immutable references to
  retained copies. Record each input ID, origin, original byte hash and
  normalized file hash. Keep PNG snapshots and the full text or JSON used for judgement.
  For rejected inputs record available metadata and violations.
- For comparisons, both source run IDs and record digests, the A/B mapping
  and references to the original evidence. Keep dependencies for the lifetime
  of the comparison.

Stage and durably publish the evidence and record before atomically storing
the record digest and terminal state together in the registry. Return a
verdict only after that transaction commits. If evidence storage fails,
record `failed` and `evidence_write_failed` in the registry when possible.
If the registry is unavailable, leave any pending reservation for recovery.
Return a storage error without a verdict. Never switch directories. Exclude
credentials, raw session transcripts and private model reasoning. Retain records through
the assignment and let the owner purge them afterwards.

### Verification

```sh
judge evidence verify --run run_02 --policy-file ./settings-screen.yaml
```

This owner-only command verifies the saved record, manifest and retained files
against registered digests. With optional `--policy-file`, also hash the supplied
original configuration and compare it to `policy_sha256` from that run.
Return JSON with the run ID, `verified` boolean and mismatched components.
On mismatch include an `error` object and exit with code 4. A changed source
file does not invalidate the history of an intact installed version.
An integrity mismatch or missing evidence prevents reuse in a comparison.
Hashes cannot establish authenticity if an attacker can replace both the
data and the registry.

## 8. Command results

Verdicts are valid results even when a candidate fails. Callers must inspect
the verdict before treating an evaluation as accepted.

Accept `--pretty` before or after a subcommand. Render only fields from the
filtered public response. Lead with the verdict, group policy inputs by
source and explain failed checks when feedback permits. Keep run IDs intact.
Show the first 12 characters of the version hash followed by an ellipsis.
The default JSON response remains the contract for automated consumers.

Wrap feedback to fit the terminal. Distinguish outcomes with text and
symbols even when color is unavailable. Suppress styling on redirected
output and when `NO_COLOR` is set. Prevent terminal control sequences from
model and document content from reaching the display.

| Exit code | Meaning |
| --- | --- |
| `0` | Completed with a verdict, including `fail`, `tie` and `inconclusive`, or successful registration, description, installation or verification. |
| `2` | Invalid arguments, input mode, comparison selection or installation conflict. |
| `3` | Policy unavailable, permission denied or assignment conflict. |
| `4` | Capture, backend, evidence, integrity, installation, response validation or internal failure. |

Errors contain `schema_version`, an `error` object with a stable `code` and
safe `message`, and a `run_id` if a run was reserved. Omit `verdict`.

```json
{
  "schema_version": 1,
  "run_id": "run_04",
  "error": {
    "code": "capture_timeout",
    "message": "The capture command did not finish in time."
  }
}
```

Judge constructs submission responses from allowed fields. Never forward
raw provider responses, capture logs, credentials or internal paths. Generate
errors and stderr diagnostics from fixed messages without model text.

- `verdict_only` returns only schema version, run ID, policy ID and version,
  operation, comparison run IDs when applicable, and the verdict. On errors
  use only the error envelope above. Discard all model prose from public output.
- `observations` also permits check details and the feedback illustrated in
  section 2. Selecting it authorizes disclosure of model-visible material.
  Even valid observations can repeat rubric text or details of a reference.

Neither mode prevents learning about the rubric from repeated verdicts.

## 9. Agent skills

Ship two versioned skills inside the Judge binary. Install them for the
**calling agent**, outside the evaluator. Neither skill grants permissions or
changes the sandbox's skill settings.

```sh
# Install both for the current user.
judge skills install

# Install only the submission skill in the current project.
judge skills install judge-submit --scope project

# Install only the authoring skill for the current user.
judge skills install judge-policy --scope user
```

| Skill | When to use it | Required guidance |
| --- | --- | --- |
| `judge-policy` | An owner wants to create or revise a Judge policy. | Draft YAML with named files, check constraints, criterion priorities, backend permissions, evidence location and feedback. Include a working example and a submission command. Explain public references, public guidance and private grading rules. Leave registration and assignment changes to an authorized owner. |
| `judge-submit` | An agent wants its own work evaluated or compared. | Use `policy describe` to discover required inputs and public guidance. Supply only direct files, parse JSON, distinguish errors from verdicts, retain run IDs alongside revisions and compare eligible runs. Follow the user's stopping instructions and report the accepted run or remaining discrepancies. |

Install independent copies for [Codex](https://developers.openai.com/codex/skills/)
and [Claude Code](https://code.claude.com/docs/en/skills). User scope defaults
to `~/.agents/skills` and also writes to `~/.claude/skills` when `~/.claude`
already exists. Resolve the user's home through the OS, including the user
profile on Windows. Project scope always targets both `./.agents/skills` and
`./.claude/skills` in the invocation directory. Each selected skill has its
own directory named after the skill, with a `SKILL.md` containing matching
`name` and distinct `description` frontmatter. Bundle the policy schema and
example with `judge-policy`. Include only public command and result examples
with `judge-submit`. Never bundle live policy data or credentials.

Install offline. Report the name, version, destination and status of each
copy as JSON. Identical installations are a successful no-op. Check all
destinations for conflicts before writing any file. Refuse to overwrite
differing content unless `--force` is supplied. Reject symlinks and Windows
reparse points in destination paths even with `--force`. Leave unrelated
files untouched. Installation
requires no model call or policy assignment.

## 10. Validation plan

### First experiment

Before building the full CLI, test the comparison rule against 20–30
human-judged pairs with references. Include clear improvements, near ties,
trade-offs between criteria and pairs where both candidates fail. Record the
human preference and acceptance decisions before running Judge.

Run each pair three times in each presentation order. Measure agreement with
the human preference, repeatability, changes when order is reversed, ties,
inconclusive results, latency and cost. Evaluate the individual candidates
as well and count false passes and false failures separately. Inspect
disagreements before choosing a model or setting release thresholds.

### Required acceptance tests

- The example policy loads its installed reference and accepts exactly one
  named direct file. Reject missing, duplicate, unknown and overridden inputs.
- Verify the public view omits private criteria, hidden input IDs and internal
  settings. Verify public-only fallback and private overrides in both operations.
- A mixed policy accepts direct and captured files together. Reordering
  arguments preserves labels. A single invalid file prevents a model call.
- Two multi-file runs keep all variants together during A/B randomization.
  A difference in the second file alone prevents the identical-input shortcut.
- Test the Rust evaluator with a fake backend. Test the actual Codex adapter
  separately for image delivery, schema enforcement and cleanup after timeout.
- Plant skills, MCP settings and instructions in the caller's environment.
  Verify that none load, that search is disabled and that a second run sees
  no state from the first. Test each policy capability independently and
  reject backend versions that cannot enforce the requested configuration.
- Change a single YAML byte, a reference, a capture script and a stored file
  in separate fixtures. Detect each change, including when a local digest is
  rewritten. Verify the untouched run against its original policy file.
- An unavailable evidence directory prevents a verdict. A check failure and
  a model timeout each leave a record when storage is available.
- Interrupt a process after reservation and again in a separate run after
  evidence publication but before digest registration. Recover both runs as
  interrupted, reject comparisons and leave a concurrent live run untouched.
  Repeating recovery must preserve those states.
- Test both skill scopes, single and combined installs, repeated installs,
  conflict protection and skill discovery in a fresh calling session.
  Installing the skills must leave the evaluator's default permissions intact.
- Test terminal and redirected reports, narrow widths, errors, feedback
  restrictions and untrusted escape sequences. Verify that changing the
  display leaves exit codes and saved evidence unchanged.
- A renamed JPEG cannot pass a PNG-only policy. Wrong dimensions, corrupt
  data and forbidden transparency fail before any model request.
- Reject malformed JSON, invalid UTF-8, NUL bytes and oversize inputs locally.
  Compare mixed submissions and keep every file aligned with its assigned
  side. Detect changed document evidence even after the originals are gone.
- Capture timeouts and missing outputs produce errors and cannot reuse a
  previous screenshot.
- Reject ambiguous assignments. Launch a capture from a different project's
  directory with a forged project variable and verify the assigned root wins.
- A failed required criterion prevents acceptance. A missing or duplicate
  model judgement produces an error.
- Inspect a captured model request using a fixture with instructions in its
  filename, metadata and visible pixels. Only the pixels reach the model,
  and the evaluator explicitly directs it to ignore instructions in them.
- Verify that embedded instructions in submitted documents stay in user
  content, and private rules and skill text stay in the instruction channel
  for evaluations and comparisons.
- Swap the internal A/B assignment with distinct observations. Verify both
  observations and the winner still map to the correct public run IDs.
  Cover inconclusive results, all ties and the identical-input explanation.
- Two identical submissions tie. Two failing candidates can still have a winner.
- A comparison uses saved evidence even after the project changes. A run
  from another assignment or policy version is rejected.
- Concurrent requests receive distinct run IDs. Confirm that reaching a legacy
  run limit cannot block evaluations or comparisons. Submission commands cannot
  change installed assets, read private records or reset the counter.
- Reject confidential policies enabling observations, MCP, skills or search.
  Use an image requesting disclosure and a valid model response containing
  a unique private phrase. Check that verdict-only output, errors and stderr
  never include that phrase or check details, including on invalid candidates.

## 11. Decisions before implementation

- Which Codex CLI version, model and reasoning level meet the quality,
  latency and subscription usage targets in the [backend evaluation](#alternatives-considered)?
- Which OS sandbox will isolate the application under test and the model
  process while supporting the owner's subscription authentication?
- How long should evidence be retained after an assignment ends?
