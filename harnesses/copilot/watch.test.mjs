import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { createWatch } from "./watch.mjs";

test("queues addressed threads in the session workspace and stops on request", async (t) => {
	const cwd = mkdtempSync(join(tmpdir(), "annox-copilot-"));
	t.after(() => rmSync(cwd, { recursive: true, force: true }));
	const annox = (...args) => execFileSync("annox", args, { cwd });
	annox("init");
	annox("list", "--as", "urn:agent:copilot");
	writeFileSync(join(cwd, "draft.md"), "A draft.\n");
	const comment = (body) => JSON.parse(annox("comment", "draft.md", "--quote", "draft",
		"--body", body, "--author", "urn:user:reviewer", "--json")).id;
	comment("@other ignore");
	const id = comment("@copilot review");
	const messages = [];
	const logs = [];
	const watch = createWatch(() => ({
		rpc: { workspaces: { getWorkspace: async () => ({ workspace: { cwd } }) } },
		log: async (message) => logs.push(message),
		send: async (message) => messages.push(message),
	}));
	t.after(watch.stop);
	await watch.command("");
	for (let i = 0; i < 50 && !messages.length; i++) await delay(100);
	assert.equal(messages.length, 1, logs.join("\n"));
	assert.equal(messages[0].mode, "enqueue");
	assert.ok(messages[0].prompt.includes(id));
	assert.match(messages[0].prompt, /ANNOX_AUTHOR=urn:agent:copilot/);
	annox("reply", id, "--body", "Done", "--author", "urn:agent:copilot");
	await delay(3000);
	assert.equal(messages.length, 1);
	await watch.command("off");
	comment("@copilot stopped");
	await delay(3000);
	assert.equal(messages.length, 1);
	assert.equal(logs.length, 2);
});
