# Changelog

Add user-facing changes under `Unreleased`. The [release workflow](doc/RELEASES.md)
moves them into a dated section and starts a fresh section for the next release.

## [Unreleased]

## [0.1.0] - 2026-12-27

- Evaluate and compare UTF-8 text, JSON and images in the same policy.
  Add a profiler report walkthrough and update both bundled skills.
  Re-register trusted policies with `--replace` after upgrading.
- Select Claude Code, Gemini CLI, or the OpenAI, Anthropic or Google API
  per policy for evaluations and comparisons. These adapters are experimental.
  [Review the upgrade steps](doc/PROVIDERS.md) before replacing existing assignments.
- Evaluate named images against a registered YAML policy with Codex CLI and a
  ChatGPT subscription. Check inputs, limit runs and control feedback per policy.
- Verify saved evidence and compare two completed evaluations against the same rubric.
- Install the bundled policy authoring and submission skills offline.
- Provide CLI archives and SHA-256 checksums for Apple Silicon and Intel macOS,
  Linux x64 and Windows x64.
- Add a walkthrough for registering, evaluating and verifying single-image and
  two-image policies. Include the MIT licence in every archive.
