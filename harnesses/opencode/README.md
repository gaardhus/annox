# annox for OpenCode

This [OpenCode 2 server plugin](https://opencode.ai/docs/build/plugins) runs `annox watch` and queues each matching thread in the session that started the watch. An idle session wakes up. A busy one handles the thread after its current turn.

## Setup

Install [annox and the skill](../../README.md#reference-implementation) on the machine running the OpenCode server. The server needs `annox` on its `PATH`. The agent uses the CLI to answer threads and suggest changes.

From a checkout, print the plugin directory with `realpath harnesses/opencode`. Add that directory to the `plugins` array in `~/.config/opencode/opencode.json`, for example

```json
{
  "plugins": ["/absolute/path/to/annox/harnesses/opencode"]
}
```

Open an annox workspace in OpenCode. Run `opencode reload` if the command isn't listed. Tested with OpenCode 2.5.1.

## Use

```text
/annox-watch            watch for threads that mention @opencode
/annox-watch @reviewer  watch for another text
/annox-watch off        stop watching
```

Start the watch, then comment `@opencode …` in your editor and save. The first time annox sees this reader in the workspace, it treats existing threads as read. Later starts pick up unread threads, including replies in threads the agent wrote in, and threads assigned to the agent's id (see `annox people`).

Only use this in workspaces where you trust everyone who can add annotations, including through git or a sync hub. They can prompt the agent. **Closing the terminal can leave the watch running** on the background server. Run `/annox-watch off` before leaving. Starting another watch at the same OpenCode location replaces the previous one. Archiving, moving or deleting the watching session or unloading the plugin also stops it.

While watching, the plugin sets the annox identity for OpenCode shells at that location, including other sessions there. The watcher and shells both use `urn:agent:opencode` ("OpenCode") so the agent's own replies don't wake it again. To override this, set `ANNOX_AUTHOR` and optionally `ANNOX_AUTHOR_NAME` in the server environment before it starts.

## Test

With Node.js 24+ and `annox` on your `PATH`, run `node --test harnesses/opencode/watch.test.mjs` from the repository root. This uses a temporary workspace and a simulated OpenCode session.
