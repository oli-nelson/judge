# Choosing a model provider

The owner selects **one backend per registered policy**. Both `evaluate` and
`compare` use that choice. A submission cannot change the destination, model
or billing method. Judge never retries a CLI login failure with an API key.

| `model.backend` | Example vision model | Authentication |
| --- | --- | --- |
| `codex-cli` | `gpt-6.2-sol` | File-backed Codex ChatGPT login |
| `claude-code` | `claude-sonnet-4-6` | `CLAUDE_CODE_OAUTH_TOKEN` |
| `gemini-cli` | `gemini-2.5-pro` | Google OAuth access token or Gemini login file |
| `openai-api` | `gpt-4.1` | `OPENAI_API_KEY` |
| `anthropic-api` | `claude-sonnet-4-6` | `ANTHROPIC_API_KEY` |
| `google-api` | `gemini-2.5-flash` | `GEMINI_API_KEY` or `GOOGLE_API_KEY` |

The five new adapters are experimental. Local tests use simulated responses
and executable stand-ins. Real authentication, regional availability, model
access and provider-specific image limits still need live verification.

All six adapters send text and JSON inline as labeled data. Images use
separate PNG attachments in policy order. Choose a vision model for any
policy with images. Text-only policies need a model that supports the
backend's response format and the full prompt size.

## Instruction handling

For both evaluation and comparison, Judge sends the task, grading criteria,
rules for handling untrusted content and any approved skill text through
the provider's system or developer instruction channel. The user message
carries input IDs, roles, comparison sides, document contents and image
attachments. Reference files are evidence too. Their contents never become
grading instructions.

| Backend | Instruction channel |
| --- | --- |
| Codex CLI | [`model_instructions_file`](https://developers.openai.com/codex/config-reference/) |
| Claude Code | [`--system-prompt-file`](https://code.claude.com/docs/en/cli-reference) |
| Gemini CLI | [`GEMINI_SYSTEM_MD`](https://geminicli.com/docs/cli/system-prompt/) |
| OpenAI Responses | [`instructions`](https://developers.openai.com/api/docs/guides/prompt-engineering/) |
| Anthropic Messages | [`system`](https://platform.claude.com/docs/en/build-with-claude/working-with-messages) |
| Google Gemini | [`systemInstruction`](https://ai.google.dev/api/generate-content) |

Use CLI versions that support the listed options. Judge stages the instructions
in a temporary file with read-only sandbox access. Only the file path goes in
the command arguments or environment. Judge never retries with a combined
user prompt. Separating instructions cannot guarantee a model will ignore
every attempt to influence the verdict.

## Change an example

Run the [demo setup](../README.md#try-it) and edit the **generated**
`$JUDGE_HOME/policies/example/policy.yaml`. Replace the whole `model` block.
For example, to use the Google Gemini API, use

```yaml
model:
  backend: google-api
  name: gemini-2.5-flash
  timeout_seconds: 90
```

For Claude Code, after setting up the CLI below, use

```yaml
model:
  backend: claude-code
  name: claude-sonnet-4-6
  timeout_seconds: 120
```

For the other backends, substitute the backend ID and a vision model accessible
to your account. Use a bare model ID, without a URL or `models/` prefix.
Omitting `reasoning` uses the selected provider's default.

Register the policy and exercise a local check first. These commands use the
demo variables from the quickstart. Add `--replace` only if you intend to
change an existing assignment.

```sh
judge policy register --file "$JUDGE_HOME/policies/example/policy.yaml" --project "$PWD" --pretty
judge evaluate --policy example --input "candidate=$JUDGE_HOME/wrong-size.png" --pretty
```

The [terminal report](../README.md#read-the-result) should suggest resizing
the image to 512 × 384 px. Judge skips the model and records the failed check.
With credentials configured, the following
submits the rubric, reference and matching candidate to the selected provider.
**API requests can incur charges.**

```sh
judge evaluate --policy example --input "candidate=$JUDGE_HOME/match.png" --pretty
```

Registration checks local configuration, not account access. Treat registration
as authorization to share all file contents, criteria and approved skill
text with that provider. Confidential mode limits feedback to the submitter.
It does not hide the submitted material from the provider.

## API setup

Make the selected key available in the environment of the `judge` process
using your secret manager. Keep secrets out of YAML, shell arguments, project
files and skills. If both Google keys are set, Judge selects `GEMINI_API_KEY`.
Use a separate OS account when agents should have no direct access to keys.

Each operation sends one HTTPS POST with inline PNGs and a JSON response schema.
Judge uses [OpenAI Responses](https://developers.openai.com/api/docs/guides/structured-outputs),
[Anthropic Messages](https://platform.claude.com/docs/en/build-with-claude/structured-outputs)
or [Google generateContent](https://ai.google.dev/api/generate-content).
The HTTPS client uses fixed endpoints, disables environment proxies and
follows no redirects. Direct API policies need no CLI installation unless
they use [trusted capture](POLICIES.md#trusted-capture).

## CLI setup

All three CLIs and capture commands use the [pinned Codex sandbox](../README.md#install).
Only `codex-cli` needs a Codex account. Each run gets a fresh working directory,
home, restricted environment and network profile. Judge discards CLI output
after reading the result. It stores the parsed judgements in private evidence.

For Claude and Gemini, put the trusted program under `$JUDGE_HOME/bin`
(default `~/.judge/bin`). Judge ignores the caller's PATH when launching it.
On macOS or Linux, for example, link the already installed executables from
a trusted terminal. Run only the commands for the selected provider.

```sh
bin="${JUDGE_HOME:-$HOME/.judge}/bin"
mkdir -p "$bin"

# Native Claude Code
ln -s "$(command -v claude)" "$bin/claude"

# Gemini CLI installed with npm
ln -s "$(command -v gemini)" "$bin/gemini"
ln -s "$(command -v node)" "$bin/node"
```

On Windows use `claude.exe`, or `node.exe` and a file symlink named
`gemini.js` pointing to the installed Gemini JavaScript entry point. Judge
also accepts a standalone native `gemini.exe` on Windows or `gemini` on Unix.
Shell wrappers and npm `.cmd` shims are unsuitable. The npm entry point must
resolve inside its installed `gemini-cli` package directory. The runtime
and package dependencies must work inside the sandbox.

Judge records hashes of the launcher and, for Node, the entry script in the
manifest. Review upgrades and re-register the policy after changing them.
The rest of the installed package and its dependencies remain trusted.

- **Claude Code** uses a subscription token from `claude setup-token`. Expose
  it as `CLAUDE_CODE_OAUTH_TOKEN` through your secret manager. Use a
  [Claude Code version](https://code.claude.com/docs/en/cli-reference) with
  `--restricted`, streaming JSON input/output and `--no-session-persistence`.
  Judge supplies the evidence through stdin and disables built-in tools.
- **Gemini CLI** uses `GOOGLE_CLOUD_ACCESS_TOKEN` if set. Otherwise it grants
  read access to a file-backed [Google login](https://geminicli.com/docs/get-started/authentication/)
  at `~/.gemini/oauth_creds.json`. Keychain-only logins require an access token.
  Judge supplies neutral `@image_00.png` references through stdin and uses
  a disposable settings file with an empty tool allowlist. Use a concrete
  model ID. The CLI must support headless image references and JSON output.

## Capabilities and errors

| Backend | Optional `reasoning` values beyond `default` |
| --- | --- |
| Codex CLI, OpenAI API | `minimal`, `low`, `medium`, `high`, `xhigh` |
| Claude Code, Anthropic API | `low`, `medium`, `high`, `xhigh`, `max` |
| Google API | `minimal`, `low`, `medium`, `high` on models with thinking levels |
| Gemini CLI | Omit the field or use `default` |

Individual models may support fewer settings. Every backend accepts
owner-approved skill text for nonconfidential policies. Only Codex CLI
supports optional web search and MCP servers. Judge rejects unsupported
grants during registration. Confidential policies disable all three.

Missing local credentials produce `provider_auth_failed` or, for Codex,
`subscription_required`. API HTTP 401/403 and 429 responses become
`provider_auth_failed` and `provider_rate_limited` respectively. A CLI
that exits unsuccessfully produces `backend_failed`. A timeout or invalid
response yields no verdict. Judge suppresses raw provider error bodies.

**Upgrading Judge** changes the evaluator fingerprint for existing assignments.
Review and re-register existing assignments with `--replace` before using
them with the new binary. Old records remain verifiable. Compare runs only
within the same active policy version.
