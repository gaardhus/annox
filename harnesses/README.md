# Agents

Ask an agent to review a document and leave suggestions on the passages it would change. You can discuss each suggestion in its thread and decide which edits to accept.

## Supported agents

The skill teaches your agent to use the annox CLI when you ask for a review. With live replies, a running session can also respond when you mention the agent in a comment and save.

| Agent | Skill | Live replies |
| --- | --- | --- |
| Claude Code | Yes | [MCP channel (preview)](#claude-code) |
| OpenCode | Yes | [Server plugin](#opencode) |
| pi | Yes | [Extension](#pi) |
| Codex | Yes | — |
| Gemini CLI | Yes | — |
| Copilot CLI | Yes | — |
| Cursor | Yes | — |

## Install the skill

Select **Also install the agent skill** in the [annox installer](https://gaardhus.github.io/annox/#install) and run the command on the machine where the agent runs. The installer puts the [skill](skills/annox/SKILL.md) in `~/.claude/skills` for Claude Code and `~/.agents/skills` for the other agents.

Open your project and run `annox init` if it has no `.annox/` directory yet. Start your agent there and try this prompt with a file in your project.

> Use annox to review README.md for clarity. Suggest edits on the original sentences and leave the file unchanged.

Give your agent its own identity so its comments and unread threads stay separate from yours. For example, start Codex with `ANNOX_AUTHOR=urn:agent:codex codex` in a POSIX shell. The live setups below assign an identity for you.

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

## Other agents

Agents that can run shell commands can use the [CLI](../README.md#reference-implementation) directly. For a custom integration, `annox watch --json` prints one thread per line. Your integration can pass those threads to a running agent.
