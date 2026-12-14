import { spawn, type ChildProcess } from "node:child_process";
import { createInterface } from "node:readline";
import type { Plugin } from "@opencode/plugin";

const INSTRUCTIONS = `A thread addressed to you in annox changed. Act on the reviewer's request.
Load the annox skill first if available. Answer with \`annox reply\`. Propose changes to their prose with
\`annox suggest\` instead of editing the file. Make one suggestion per change, even for a paragraph.
Then mark the thread read with \`annox read ID\`. If it needs nothing from you, just mark it read.`;

export default {
	id: "annox",
	async setup(ctx) {
		// A server can host multiple sessions. Only one should answer a given thread.
		let watch: { child: ChildProcess; sessionID: string } | undefined;
		const author = process.env.ANNOX_AUTHOR || "urn:agent:opencode";
		const name = process.env.ANNOX_AUTHOR_NAME || (author === "urn:agent:opencode" ? "OpenCode" : undefined);
		const identity = { ANNOX_AUTHOR: author, ANNOX_AUTHOR_NAME: name };

		function stop() {
			watch?.child.kill();
			watch = undefined;
		}

		// Match the watcher's identity without changing the server's process environment.
		await ctx.shell.hook("create.before", ({ env }) => {
			if (watch) Object.assign(env, identity);
		});

		const controller = new AbortController();
		const events = ctx.event.subscribe({
			types: ["session.archived", "session.deleted", "session.moved"],
			signal: controller.signal,
		});
		async function monitor() {
			for await (const event of events) {
				if (event.data.sessionID === watch?.sessionID) stop();
			}
		}
		void monitor().catch((error) => {
			if (!controller.signal.aborted) {
				stop();
				console.error("annox watch lost session events", error);
			}
		});

		await ctx.command.transform((editor) => {
			editor.add({
				name: "annox-watch",
				description: "Answer annox threads mentioning TEXT (default @opencode), or stop with off",
				async execute({ sessionID, prompt }) {
					const mention = prompt.text.trim() || "@opencode";
					stop();
					if (mention === "off") return;

					const child = spawn("annox", ["watch", "--json", "--mention", mention, "--assigned"], {
						cwd: ctx.location.directory,
						env: { ...process.env, ...identity },
						stdio: ["ignore", "pipe", "pipe"],
					});
					watch = { child, sessionID };

					async function fail(error: string) {
						if (watch?.child !== child) return;
						stop();
						const text = `annox watch stopped: ${error}`;
						await ctx.session.synthetic({ sessionID, text, description: text, resume: false })
							.catch(() => console.error(text));
					}

					let stderr = "";
					child.stderr.on("data", (chunk) => {
						stderr = (stderr + chunk).slice(-2000);
					});
					child.on("error", (error) => void fail(error.message));
					child.on("close", (code) => void fail(stderr.trim() || `exit ${code}`));

					const lines = createInterface({ input: child.stdout });
					async function deliver() {
						for await (const line of lines) {
							if (watch?.child !== child) break;
							const thread = JSON.parse(line);
							await ctx.session.synthetic({
								sessionID,
								description: `annox · ${thread.kind} on ${thread.path}${thread.line ? ":" + thread.line : ""}`,
								text: `${INSTRUCTIONS}\n\n${line}`,
								delivery: "queue",
								resume: true,
							});
						}
					}
					void deliver().catch((error) => fail(String(error)));
				},
			});
		});

		return () => {
			controller.abort();
			stop();
		};
	},
} satisfies Plugin.Plugin;
