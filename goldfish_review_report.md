Status: resolved

# Goldfish Annotated Review Report

**Round 2** · [spec.md](spec.md) · lines 1–664 · Review closed by owner

**Decision** The owner skipped all six findings (design-2-1 through
design-2-5 and structural-2-1) and ended the loop after two rounds.
No Round 2 edits were applied. Round 1 changes remain in the specification.

**Result** Both reviewers completed. Round 2 found no blockers, five major
issues and one nit. The loop ended before convergence. The proposals below
remain for reference only.

**Scope** Both fresh reviewers read their personas, the EGM Feature
Specification Standard and both verified text inputs. The entire spec is
active and [idea.md](idea.md) is read-only. No images or attachments.
The structural review found no hierarchy, table, list or fence problems.
Four JSON and two YAML examples parsed. The reversed A/B example matched
the public result. No runtime or sandbox tests ran.

**Carried decisions** Keep the standalone CLI and subscription-based Codex
backend. Aggregate resource limits remain a settled risk. The proposed
acquisition change only enforces the existing per-file limit earlier.

Reviewed spec SHA-256 `33345bdd8a0115d973ce20f63f700c637fa191d7f192578c0e76c89e9df29f5c`

## Prioritized Findings & AI Suggestions

### design-2-1 · Who can administer Judge? · Major · egm-design

- **Affected scope** [spec.md:L120–L125](spec.md#L120-L125), [spec.md:L212–L221](spec.md#L212-L221), [spec.md:L508–L516](spec.md#L508-L516), [spec.md:L651–L652](spec.md#L651-L652) (§§3, 4, 7, 10)
- **Discrepancy** The spec calls verification owner-only but does not define how Judge distinguishes the owner from a submitting agent with access to the same executable and OS account.
- **Rationale** An agent that can run every Judge command could invoke administrative operations even if submission commands correctly reject overrides.
- **AI suggestion** PROPOSE FIX
- **Justification** Keep the agreed standalone CLI and document its actual authority. The new issue concerns command access, beyond the documented ability to edit files directly.
- **Proposed edit** in §4, after Same-account limitation
  - Define registration, assignment changes, verification and purge as owner workflows. State that v0.1 assumes cooperative callers with unrestricted CLI access. For untrusted agents, require an external runner that exposes only evaluate and compare with validated arguments, blocks arbitrary execution and denies direct access to private state. In §7 label verification an owner workflow. In §10 distinguish submission-interface tests from external runner tests. No local service is required.

### design-2-2 · Prove isolation before relying on model results · Major · egm-design

- **Affected scope** [spec.md:L249–L270](spec.md#L249-L270), [spec.md:L301–L331](spec.md#L301-L331), [spec.md:L595–L606](spec.md#L595-L606), [spec.md:L616–L621](spec.md#L616-L621), [spec.md:L658–L663](spec.md#L658-L663) (§§4, 5, 10, 11)
- **Discrepancy** The first experiment measures judgement quality before showing that authenticated image evaluation and trusted capture can operate under the required restrictions.
- **Rationale** An otherwise successful quality benchmark could use an environment that cannot meet the release requirements.
- **AI suggestion** PROPOSE FIX
- **Justification** Use an early feasibility experiment to decide what can ship. The proposed first test environment is macOS, based on the development workspace. This is a proposed test target, not a platform support commitment.
- **Proposed edit** in §10, before First experiment
  - Add a macOS feasibility check. Record the OS build, sandbox mechanism and Codex version. Use disposable fixtures to show that subscription-authenticated image judgement succeeds while the model cannot read the project or use unauthorized tools. Separately test that an app launched by a capture script cannot read policy or credentials or modify capture output. Block model evaluation if the first check fails. Disable capture registration if only the second fails and withhold full v0.1 sign-off until both pass. Never relax isolation or switch billing. Record the selected sandbox in §11 once verified.

### design-2-3 · Enforce each file’s limit during acquisition · Major · egm-design

- **Affected scope** [spec.md:L181–L189](spec.md#L181-L189), [spec.md:L200–L204](spec.md#L200-L204), [spec.md:L242–L264](spec.md#L242-L264), [spec.md:L358–L374](spec.md#L358-L374), [spec.md:L477–L500](spec.md#L477-L500) (§§3, 4, 6, 7)
- **Discrepancy** Judge takes a snapshot before the spec clearly requires enforcement of max_bytes. A growing file, pipe or oversized capture could consume resources before validation begins.
- **Rationale** Checking size just before decoding is too late to bound the original read or a script’s output.
- **AI suggestion** PROPOSE FIX
- **Justification** The existing policy already limits each file. Apply that limit from the first byte. The reviewer also repeated the aggregate concurrency and storage concern from Round 1. That part stays settled under design-1-4 and structural-1-2.
- **Proposed edit** in §4 Direct submission and Trusted capture, §6 Deterministic checks, §10 tests
  - Require regular files and reject special files without blocking. Stream each snapshot with at most max_bytes plus one byte for overflow detection. Stop at overflow and return the existing size violation without invoking the model. Enforce the capture file limit during writing, terminate the capture on overflow and clean up partial files. Test a pipe, a growing file, the exact limit, one byte over and oversized capture. Do not introduce global quotas.

### design-2-4 · Recover live subprocesses after parent death · Major · egm-design

- **Affected scope** [spec.md:L255–L264](spec.md#L255-L264), [spec.md:L327–L331](spec.md#L327-L331), [spec.md:L459–L473](spec.md#L459-L473), [spec.md:L627–L630](spec.md#L627-L630) (§§4, 5, 7, 10)
- **Discrepancy** Registry recovery covers abandoned records but leaves the lifetime of running capture and model descendants unspecified.
- **Rationale** A surviving child could continue consuming quota, retain access to disposable credentials or hold an inherited lock that prevents recovery.
- **AI suggestion** PROPOSE FIX
- **Justification** Keep the accepted run states and budget rules. Extend recovery to work in flight when the parent dies.
- **Proposed edit** in §7 Run lifecycle with corresponding checks in §§4, 5, 10
  - Keep the run lock exclusive to the supervising Judge process and prevent inheritance across child launches. Associate each run with an OS-managed process group or sandbox that can terminate the entire descendant tree on supervisor death. Before finalizing recovery, verify termination and remove temporary authentication material, staged inputs and capture output. Quarantine uncommitted evidence separately. If cleanup cannot be verified, report a recovery error and keep the run ineligible. Kill the parent during capture and model execution with a live child and grandchild, then verify cleanup and a single retained budget charge.

### design-2-5 · Which images count toward a criterion? · Major · egm-design

- **Affected scope** [spec.md:L186–L198](spec.md#L186-L198), [spec.md:L382–L392](spec.md#L382-L392), [spec.md:L405–L432](spec.md#L405-L432) (§§3, 6)
- **Discrepancy** Each criterion names specific input IDs, but the model sees every image and lacks an explicit rule limiting the evidence for each judgement.
- **Rationale** A notification toggle present only in a light-theme screenshot could incorrectly satisfy a dark-theme criterion.
- **AI suggestion** PROPOSE FIX
- **Justification** Keep one model call per run. Define what each judgement may use and distinguish that instruction from enforced separation.
- **Proposed edit** in §6 Model evaluation and Blind comparison, §10 tests
  - Include an explicit list of permitted image labels with each criterion. Evaluate only those labels. In comparisons expand each listed candidate ID into its A and B variants and include only the listed shared references for that criterion. An unrelated image cannot satisfy the requirement. State that all files remain visible in a shared model context. Use separate policies and runs when visibility must be isolated. Test both operations with a control present only in the wrong theme.

### structural-2-1 · Point the release question to the experiment · Nit · egm-structural

- **Affected scope** [spec.md:L595–L606](spec.md#L595-L606), [spec.md:L660–L661](spec.md#L660-L661) (§§10–11)
- **Discrepancy** The backend evaluation link points to the CLI/API trade-offs instead of the quality and cost experiment. The question implies thresholds already exist.
- **Rationale** Readers following the link cannot find the proposed measurements or tell which thresholds remain undecided.
- **AI suggestion** PROPOSE FIX
- **Justification** This small edit makes the open decision match the experiment.
- **Proposed edit** in §11, first question
  - Replace the first question with “What quality, latency and subscription usage thresholds should follow from the [first experiment](#first-experiment), and which Codex version, model and reasoning level meet them?”

## Round 1 archive

**Status** Resolved

**Target** [spec.md](spec.md) · Round 1 · Full feature specification

**Result** Six changes applied across seven findings. The two remaining
findings describe the same accepted risk. No items were contested, escalated
or declined by the resolver. Round 1 was not clean. Resolution records the
owner's decisions and does not establish convergence.

## Decisions

| Item | Finding IDs | Outcome in the revised spec |
| --- | --- | --- |
| 1 | design-1-1, structural-1-1 | [Accepted](spec.md#alternatives-considered). Use the existing Codex subscription and document the direct API trade-offs. |
| 2 | design-1-2 | [Modified](spec.md#4-trust-and-input-acquisition). Standalone CLI in v0.1. Defer the service. Document same-account limitations and bind capture to the registered project. |
| 3 | design-1-3 | [Accepted](spec.md#8-command-results). Confidential policies require verdict-only output and disabled tools. |
| 4 | design-1-4, structural-1-2 | Skipped by the owner. Aggregate concurrency and storage exhaustion remain accepted risks for this round. |
| 5 | design-1-5 | [Accepted](spec.md#run-lifecycle). Recover abandoned runs, preserve charges and require verified completion. |
| 6 | design-1-6 | [Accepted](spec.md#blind-comparison). Map winner and observations together. |
| 7 | structural-1-3 | [Accepted](spec.md#5-rust-implementation-and-model-backends). Move secret handling and the backend restriction into current requirements. |

**Preflight** Passed for two text files, zero images and zero attachments.
The full feature specification is active. [idea.md](idea.md) is read-only context.
There is no implementation plan section. Both fresh reviewers confirmed reading
their persona, both files and the EGM Feature Specification Standard.
Design critic and structural reviewer both completed. The structural reviewer
found no broken Markdown or heading hierarchy. All three JSON and two YAML
examples parsed. No implementation or sandbox was tested.

Reviewed spec SHA-256 `28ff1da8ccfd705591e0b3a6312763e7bb3daf27fc67ebb470f30272ddbfcfde`

Revised spec SHA-256 `33345bdd8a0115d973ce20f63f700c637fa191d7f192578c0e76c89e9df29f5c`

## Prioritized Findings & AI Suggestions

These are the original proposals and line numbers from the 576-line draft.
The decisions above supersede them and link to the revised sections.

### design-1-1 · Backend alternatives · Blocker · egm-design

- **Affected scope** `spec.md:L31–L41`, `spec.md:L202–L205`, `spec.md:L282–L320` (§§1, 4, 5)
- **Discrepancy** The spec rules out an unrestricted evaluator under the caller’s account, but only lists direct APIs as future work.
- **Rationale** The standard requires concrete reasons for choosing among viable designs.
- **AI suggestion** PROPOSE FIX
- **Justification** Keep the requested Codex-only scope. Make its cost and the condition for reconsidering it explicit.
- **Proposed edit** in §5 before Planned adapters
  - Add “Alternatives considered”. A direct API could send labeled images without a CLI process and omit tools at request construction. It would require separate API credentials, provider-specific image and response handling and separate orchestration for optional skills. For v0.1, reuse the Codex workflow and test one transport. Accept process startup, sandbox maintenance and version-specific image and permission checks. Revisit the API option if the isolation tests fail or measured startup and operating costs exceed the owner’s limits. Do not silently fall back.

### structural-1-1 · Alternatives section · Blocker · egm-structural

- **Affected scope** `spec.md:L258–L320`, `spec.md:L569–L576` (§§5, 11)
- **Discrepancy** No section evaluates viable alternatives and their rejection rationale.
- **Rationale** Future transport names and open questions do not document a design decision.
- **AI suggestion** PROPOSE FIX
- **Justification** This is the same gap as design-1-1. One section can resolve both.
- **Proposed edit** in §5
  - Use the single alternatives section proposed in design-1-1. Link the outstanding backend validation decision in §11 to that section.

### design-1-2 · Assignment identity and capture isolation · Blocker · egm-design

- **Affected scope** `spec.md:L115–L120`, `spec.md:L202–L212`, `spec.md:L233–L252`, `spec.md:L569–L576` (§§3, 4, 11)
- **Discrepancy** Two projects can share a caller and policy ID. The capture script gets an output path but no authenticated project binding. Deployment and identity remain open.
- **Rationale** The evaluator cannot reliably authorize a capture or keep project code away from its own credentials without defining the boundary.
- **AI suggestion** PROPOSE FIX
- **Justification** A concrete first deployment can preserve the existing submission syntax. This local deployment and its one-active-assignment restriction are proposals for owner approval.
- **Proposed edit** in §§3–4, 10–11
  - Specify a local evaluator service under a separate OS account. Authenticate the client by OS peer identity on a local socket. Use a distinct submitting identity from the owner. Enforce one active assignment per (caller identity, policy ID), rejecting collisions. Only the owner binds an immutable project ID and root. Stage a per-run project snapshot from that binding in a separate unprivileged application sandbox. Pass its handle to the trusted script as JUDGE_PROJECT, never from caller input. Keep the output and evaluator files out of the application sandbox. Replace the open deployment question and test two projects, conflicting bindings, forged IDs and cross-project run reuse.

### design-1-3 · Disclosure through model feedback · Major · egm-design

- **Affected scope** `spec.md:L216–L224`, `spec.md:L291–L310`, `spec.md:L351–L360`, `spec.md:L469–L475` (§§4–6, 8)
- **Discrepancy** An otherwise valid free-text observation could repeat private rubric or reference content. Enabled tools create other disclosure paths.
- **Rationale** Valid JSON does not make model prose safe to disclose.
- **AI suggestion** PROPOSE FIX
- **Justification** Keep actionable feedback available for nonconfidential work. Require explicit permission before disclosing sensitive content.
- **Proposed edit** in §§3–5, 8, 10–11
  - Define observations mode as owner consent to disclose model-visible content to the caller. For confidential rubrics require verdict_only, emit only evaluator-generated metadata, verdicts and fixed error messages, and disable external tools. Require owner approval of provider data transfer for every policy and of each additional destination for enabled tools. Reject incompatible configurations. Test a valid response containing a private sentinel and a screenshot requesting disclosure. Verify no sentinel reaches restricted output, errors or diagnostics.

### design-1-4 · Aggregate resource limits · Major · egm-design

- **Affected scope** `spec.md:L172–L198`, `spec.md:L324–L341`, `spec.md:L405–L425` (§§3, 6, 7)
- **Discrepancy** File limits and run counts do not bound total upload bytes, decoded pixels, simultaneous processes, capture and model output or retained evidence.
- **Rationale** A burst of allowed requests can exhaust resources before results are saved.
- **AI suggestion** PROPOSE FIX
- **Justification** Budgeting by run alone does not bound peak memory or cumulative disk usage.
- **Proposed edit** in §§3, 6–8, 10
  - Require finite operator-configured ceilings for aggregate bytes, decoded pixels, concurrent jobs, capture and model output, and retained storage. Validate worst-case comparison sizes at registration. Bound streamed submissions before buffering. Reserve capacity with the run slot before work. Return capacity_exceeded (exit 4) without charging on admission failure. Enforce runtime limits, stop over-limit work, record an error and retain the charge after admission. Test concurrent assignments, output overflow and a full evidence store.

### structural-1-2 · Service-wide capacity · Major · egm-structural

- **Affected scope** `spec.md:L324–L341`, `spec.md:L403–L425` (§§6–7)
- **Discrepancy** No aggregate scalability limits or mitigation are given for sandbox creation and evidence retention across assignments.
- **Rationale** Independent per-assignment limits still allow cumulative overload.
- **AI suggestion** PROPOSE FIX
- **Justification** Consolidate this with design-1-4 so all overload outcomes are defined in one place.
- **Proposed edit** in §§6–7
  - Add one “Capacity and overload” subsection as in design-1-4. Cross-reference it from retention. Protect retained records and reject new work when full until the owner frees eligible storage.

### design-1-5 · Interrupted runs · Major · egm-design

- **Affected scope** `spec.md:L326–L331`, `spec.md:L405–L425` (§§6–7)
- **Discrepancy** A crash can occur between reserving budget, writing evidence and registering its digest.
- **Rationale** An interrupted run can consume a slot without a trace or leave apparently complete evidence that lacks a trusted digest.
- **AI suggestion** PROPOSE FIX
- **Justification** One authoritative state transition lets readers distinguish verified results from partial work.
- **Proposed edit** in §§6–7, 10
  - Atomically create a durable pending run with the budget charge. Publish staged evidence before atomically storing its digest and marking the run complete in the registry. Return or compare verdicts only from verified complete runs. On restart mark abandoned pending runs interrupted, retain the charge, quarantine uncommitted output and release temporary capacity. Keep the registry error even if evidence storage is unavailable. Test crashes at both write boundaries.

### design-1-6 · Blind comparison explanations · Major · egm-design

- **Affected scope** `spec.md:L93–L107`, `spec.md:L373–L384`, `spec.md:L559–L560` (§§2, 6, 10)
- **Discrepancy** A per-criterion label cannot explain the difference. Swapping A and B in free text can misattribute evidence.
- **Rationale** The result example promises a correctly labeled explanation even when internal order is reversed.
- **AI suggestion** PROPOSE FIX
- **Justification** Make Judge responsible for presentation and preserve verdict-only filtering.
- **Proposed edit** in §§2, 6, 8, 10
  - Require a judgement plus separate A and B observations per criterion, each describing only its own image set without side labels. Render the deciding criterion after mapping fields to left and right. For all ties report no meaningful difference across criteria. For identical files use “All corresponding normalized images are identical.” Suppress explanations in verdict_only mode. Test both orders with different observations, ties and inconclusive outcomes.

### structural-1-3 · Current rules under a future heading · Nit · egm-structural

- **Affected scope** `spec.md:L312–L320` (§5)
- **Discrepancy** Secret handling and the v0.1 backend restriction sit under “Planned adapters after v0.1”.
- **Rationale** Readers may skip current requirements when reading only the first-release design.
- **AI suggestion** PROPOSE FIX
- **Justification** Moving the paragraph preserves the existing rules.
- **Proposed edit** in §5 lines 319–320
  - Move the secret-handling sentence to the common backend requirements and the backend restriction to the start of “Codex CLI in v0.1”.
