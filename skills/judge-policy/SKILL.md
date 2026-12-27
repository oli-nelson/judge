---
name: judge-policy
description: Draft or revise a Judge file evaluation policy for an owner. Use for defining criteria, evidence, reference files, input sources and feedback permissions.
---

# Author a Judge policy

Work from the owner's acceptance criteria. For a request to have your own work
evaluated against an existing policy, use the submission workflow instead.

1. Copy the [example](references/example.yaml) and check it against the
   [schema](references/policy.schema.json). Replace the example evidence directory with an
   absolute private directory outside the project. Keep the bundle, evidence
   and Judge state outside the submitting agent's working tree.
2. Give each file a unique ID and a positive byte limit. Mix input types
   freely across IDs. Pick one check configuration per ID.
   - For PNG or JPEG include exact oriented dimensions and an alpha rule.
   - For UTF-8 prose, code, Markdown, CSV or logs use
     `checks: {formats: [text], max_bytes: 16384}`. For JSON use
     `checks: {formats: [json], max_bytes: 16384}` to require valid syntax.
     Neither allows NUL bytes or image checks. Keep files small enough for
     two submissions in one model request. Judge sends all text verbatim
     as data. Exclude secrets and never execute submitted code.

   Choose a source for each file.

   - `{type: policy, path: assets/target.png}` loads a fixed reference from
     inside the bundle.
   - `{type: direct}` accepts an agent-supplied file. This cannot establish
     where it came from.
   - `{type: capture, command: ["./collect.sh"], timeout_seconds: 30}` pins
     one self-contained trusted program. It reads `JUDGE_PROJECT` and writes
     one new regular file to `JUDGE_OUTPUT`. Keep untrusted application code
     isolated from that output and never run it with capture privileges.
3. List the exact input IDs relevant to each requirement. Every input must be
   used and each criterion needs a direct or captured candidate. All criteria
   must pass. Put the most important first because comparison stops at the
   first non-tie. Count each candidate twice and each reference once toward
   the 20-file comparison limit.
4. Choose the owner's authorized backend, model, timeout and budget.
   Choose a vision model whenever images are involved.
   Use `codex-cli`, `claude-code` or `gemini-cli` for sandboxed CLI execution.
   Direct `openai-api`, `anthropic-api` and `google-api` requests may incur
   API charges. Keep credentials outside policy files and commands. Omit
   `reasoning` for provider defaults, especially with Gemini CLI. Only
   `codex-cli` supports web search and MCP. All backends can receive approved
   skill text. Keep optional capabilities disabled unless the owner explicitly
   approves them. Confidential policies require `feedback: verdict_only`,
   no MCP servers, no skills and no search. Observations may reveal the rubric
   and reference details. The provider receives normalized images, full text
   and criteria in either mode.
5. Present the draft and the owner registration command. Registration and
   replacement require the owner's authorization. Explain that registration
   approves data transfer to the model and any enabled destinations.

```sh
judge policy register --file ./policy.yaml --project /absolute/project
```

For the example, give the submitter the policy ID, direct file constraints
and this command. Omit private paths and criteria from that handoff.

```sh
judge evaluate --policy example --input candidate=./screenshot.png
```
