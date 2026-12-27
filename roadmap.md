# Judge roadmap

The [v0.1 specification](spec.md) defines the release requirements. Each phase
below has a testable milestone. Phases 1 and 3–6 are implemented. Phase 2 was skipped.

## 1. Prototype

**Working on macOS.** The [example](README.md#try-it) returned a color
failure for different circles and passed matching images using Codex CLI
0.180.0. The isolation test verified file access with synthetic credentials.
These smoke tests do not establish model reliability or full isolation.

Build a standalone Rust CLI that evaluates one direct image against a policy
reference. Run Codex CLI in an ephemeral sandbox with subscription authentication,
validate structured judgements and emit JSON. Save enough evidence to inspect
the run. Demonstrate that forbidden project reads fail and a two-image request
succeeds with tools disabled.

## 2. Validation

**Skipped at owner request.** No human-labelled benchmark has been run.

Run the [first experiment](spec.md#first-experiment) on 20–30 human-labelled
pairs. Use an experiment harness for repeated A/B trials before building the
public comparison command. Measure agreement, order bias, repeatability,
false passes and failures, latency and subscription usage. Use the results
to choose the model, reasoning level and release thresholds.

## 3. Core engine

**Implemented.** Registration binds a policy to a local project. Offline tests cover input ordering, criterion bindings, budgets and feedback filtering.

Generalize the prototype to multiple named files, criterion-specific inputs,
registered policies and project assignments. Complete deterministic checks,
budget enforcement and the backend abstraction. Test the evaluator independently
of Codex. See the [provider guide](doc/PROVIDERS.md) for additional experimental adapters.

## 4. Evidence

**Implemented.** Tests cover altered snapshots, failed storage, concurrent reservations and interrupted runs.

Pin policies and asset manifests, verify evidence against separate registry
digests and implement the owner verification command. Exercise crash recovery
and concurrent reservations. Only verified completed runs may be compared.

## 5. Advanced evaluation

**Implemented.** Tests cover saved comparisons, confidentiality, capture failures and sandbox access.

Add blind comparisons of saved submissions, trusted capture scripts and the
full feedback controls. Verify that swapping presentation order preserves
the public labels and that confidential submissions expose no model prose.

## 6. Agent integration

**Implemented.** Both [bundled skills](README.md#install-the-agent-skills)
passed validation and were discovered in a fresh Codex session. The submission
command from that session passed on the matching fixture, and the saved record
verified. Integration tests cover both scopes, conflicts and symlink rejection.

Bundle the policy-authoring and submission skills. Test offline installation,
both scopes and safe upgrades. Document setup and run the complete workflow
from a fresh agent session using the installed skills.

## Terminal reports

**Implemented.** [`--pretty`](README.md#read-the-result) groups policy inputs,
explains file check failures and shows per-criterion feedback when permitted.
Agents continue to use the default JSON output.
