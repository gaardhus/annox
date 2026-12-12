import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import plugin from "./index.ts";

test("queues addressed threads in the watching session and ignores its replies", async (t) => {
	const directory = mkdtempSync(join(tmpdir(), "annox-opencode-"));
	const annox = (...args) => execFileSync("annox", args, { cwd: directory });
	t.after(() => rmSync(directory, { recursive: true, force: true }));
	annox("init");
	// Establish the reader’s baseline before the reviewer comments.
	annox("list", "--as", process.env.ANNOX_AUTHOR || "urn:agent:opencode");
	writeFileSync(join(directory, "draft.md"), "A draft.\n");
	for (const body of ["@someone else", "@opencode review this"]) {
		annox("comment", "draft.md", "--quote", "draft", "--body", body, "--author", "urn:user:reviewer");
	}

	let command, shell;
	const messages = [];
	const cleanup = await plugin.setup({
		location: { directory },
		command: { transform: (edit) => edit({ add: (definition) => (command = definition) }) },
		shell: { hook: (_, callback) => (shell = callback) },
		event: { subscribe: async function* () {} },
		session: { synthetic: async (message) => messages.push(message) },
	});
	t.after(cleanup);
	const execute = (text) => command.execute({ sessionID: "review", prompt: { text } });
	await execute("");
	for (let i = 0; i < 100 && !messages.length; i++) await delay(100);
	assert.equal(messages.length, 1);
	const [message] = messages;
	assert.equal(message.sessionID, "review");
	assert.equal(message.delivery, "queue");
	assert.equal(message.resume, true);
	const thread = JSON.parse(message.text.split("\n").at(-1));
	assert.equal(thread.body, "@opencode review this");

	const env = { ...process.env };
	shell({ env });
	assert.equal(env.ANNOX_AUTHOR, process.env.ANNOX_AUTHOR || "urn:agent:opencode");
	execFileSync("annox", ["reply", thread.id, "--body", "Done"], { cwd: directory, env });
	await delay(3000); // Longer than the watcher's two-second settle interval.
	assert.equal(messages.length, 1);
	await execute("off");
	const after = {};
	shell({ env: after });
	assert.deepEqual(after, {});
});
