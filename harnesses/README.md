# Agents

Ask an agent to review a document and leave suggestions on the passages it would change. You can discuss each suggestion in its thread and decide which edits to accept.

## Supported agents

The skill teaches your agent to use the annox CLI when you ask for a review. With live replies, a running session can also respond when you mention the agent in a comment and save.

| Agent | Skill | Live replies |
| --- | --- | --- |
| Claude Code | Yes | [MCP channel (preview)](#claude-code) |
| OpenCode | Yes | [Server plugin](#opencode) |
| pi | Yes | [Extension](#pi) |
| Codex | Yes | [CLI queue](#codex) |
| Antigravity CLI | [Separate setup](#antigravity-cli) | [Streaming session](#antigravity-cli) |
| Gemini CLI | Yes | [ACP](#gemini-cli-cursor-and-other-acp-agents) |
| Copilot CLI | Yes | [Extension (experimental)](#copilot-cli) |
| Cursor | Yes | [ACP (experimental)](#gemini-cli-cursor-and-other-acp-agents) |

## Install the skill

Select **Also install the agent skill** in the [annox installer](https://gaardhus.github.io/annox/#install) and run the command on the machine where the agent runs. The installer puts the [skill](skills/annox/SKILL.md) in `~/.claude/skills` for Claude Code and `~/.agents/skills` for the other agents except [Antigravity CLI](#antigravity-cli).

Open your project and run `annox init` if it has no `.annox/` directory yet. Start your agent there and try this prompt with a file in your project.

> Use annox to review README.md for clarity. Suggest edits on the original sentences and leave the file unchanged.

Give your agent its own identity so its comments and unread threads stay separate from yours. For example, start Codex with `ANNOX_AUTHOR=urn:agent:codex codex` in a POSIX shell. Use the same identity for the watcher and the agent.

## Live replies

**Only enable live replies in a trusted workspace.** Anyone who can add annotations, including collaborators through Git or a sync hub, can prompt your agent. Replies in threads the agent has joined also reach it without another mention.

### Claude Code

Register the annox MCP server in your project. Claude Code channels are a research preview, so explicitly load the channel when starting the session.

```sh
claude mcp add annox -- annox mcp --author urn:agent:claude \
  --name Claude --channel --mention @claude
claude --dangerously-load-development-channels server:annox
```

Select a passage in your editor, comment `@claude Can you shorten this?` and save. Look for the reply or suggestion in your editor.

### OpenCode

From the root of an [annox checkout](https://github.com/gaardhus/annox), run `realpath harnesses/opencode`. Add the resulting path to the `plugins` array in `~/.config/opencode/opencode.json` on the OpenCode 2 server. Make sure the server can run `annox` on its `PATH`.

Open your project in OpenCode and run `/annox-watch`. Mention `@opencode` in a new comment and save. Run `/annox-watch off` before leaving because the server can keep watching after you close the terminal. See the [plugin guide](opencode/README.md) for a sample configuration.

### pi

Install the [extension](pi/README.md) from the root of an [annox checkout](https://github.com/gaardhus/annox).

```sh
pi install ./harnesses/pi
```

Start pi in your project and run `/annox-watch`. Mention `@pi` in a comment and save. Run `/annox-watch off` to stop.

### Codex

Start Codex in your project with `ANNOX_AUTHOR=urn:agent:codex codex`. Use `/status` to find the session ID. In a second terminal in the same project, run the [watcher](codex/watch.py) from an annox checkout with Python 3.8 or later. Replace `SESSION_ID` with that ID.

```sh
python3 /path/to/annox/harnesses/codex/watch.py SESSION_ID
```

Write `@codex Can you clarify this?` in a comment and save. The watcher uses [codex queue](https://developers.openai.com/codex/cli/reference#codex-queue) to send the thread ID to that session. Codex reads the latest discussion when it handles the message. Run `codex queue --help` to check availability. If your CLI lacks this command, update Codex first.

Press Ctrl+C in the second terminal to stop watching. Closing Codex leaves the watcher running and messages can accumulate until you resume the session. Stopping the watcher leaves queued messages in place.

### Copilot CLI

The [annox extension](copilot/) uses the experimental extension API in GitHub Copilot CLI 1.0.125. It needs Node.js and `annox` on your `PATH`. Copilot supplies the SDK. From the root of an [annox checkout](https://github.com/gaardhus/annox), install both files for your user account.

```sh
mkdir -p ~/.copilot/extensions/annox
cp harnesses/copilot/extension.mjs harnesses/copilot/watch.mjs ~/.copilot/extensions/annox/
```

Start `copilot --experimental` in your project and approve the extension launch. Run `/annox-watch`, then write `@copilot Can you shorten this?` in a comment and save. The extension queues the thread ID in that session. Copilot reads the discussion and replies as `urn:agent:copilot`.

Use `/annox-watch @reviewer` to watch a different mention or `/annox-watch off` to stop. Messages already queued stay in the session. If the command is missing, check `/extensions manage` and your CLI version.

### Antigravity CLI

Run the [watcher](live/watch.py) from an annox checkout with Python 3.9 or later. Sign in to `agy` first. For [Antigravity skill discovery](https://antigravity.google/docs/skills/), put the skill in your project's `.agents/skills/annox/` or install it globally with `install.sh --skill --skill-dir ~/.gemini/config/skills`.

From the project you want reviewed, start a dedicated [streaming session](https://antigravity.google/docs/cli/headless/).

```sh
python3 /path/to/annox/harnesses/live/watch.py antigravity
```

Wait for “session ready”, then comment `@antigravity Is this claim clear?` and save. The watcher sends one thread ID at a time to the same conversation. Headless mode cannot ask you to approve commands. If your settings block annox, use the interactive ACP option below. Press Ctrl+C to stop.

### Gemini CLI, Cursor and other ACP agents

The watcher can start a dedicated [Agent Client Protocol](https://agentclientprotocol.com/) session in your current directory. Use Python 3.9 or later, sign in with your agent's CLI first and make sure it can run `annox`. Choose one command from an annox checkout, replacing the path with yours.

```sh
# Gemini CLI (@gemini)
python3 /path/to/annox/harnesses/live/watch.py gemini

# Cursor CLI (@cursor, experimental)
python3 /path/to/annox/harnesses/live/watch.py cursor

# Antigravity CLI (@antigravity) with interactive permission prompts
python3 /path/to/annox/harnesses/live/watch.py antigravity --acp agy acp
```

The presets run `gemini --acp` and `cursor-agent acp`. Cursor uses your existing `agent login` credentials. Wait for “session ready” before mentioning the agent in a comment. If the agent requests permission, review the tool call in the terminal and type `y` to allow it once. The watcher declines requests without a terminal or a one-time approval option. The agent's own settings still govern actions it can take without asking.

To use another ACP v1 agent, pass its command after `--acp`. For example, `watch.py reviewer --mention @editor --acp my-agent serve` follows `@editor` as `urn:agent:reviewer`. The agent must support text prompts over stdio and provide its own shell tools.

Press Ctrl+C to end the session. Restarting creates a new conversation and picks up unread threads. Run only one watcher per agent identity in a project.

## Other agents

Agents that can run shell commands can use the [CLI](../README.md#reference-implementation) directly. For a custom integration, `annox watch --json` prints one thread per line. Your integration can pass those threads to a running agent.
