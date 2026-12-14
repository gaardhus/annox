import { spawn } from "node:child_process";
import { createInterface } from "node:readline";

export function createWatch(getSession) {
	let current;
	function stop() {
		current?.child?.kill();
		current = undefined;
	}

	async function command(arg) {
		const session = getSession();
		if (arg && arg !== "off" && !arg.startsWith("@")) {
			return session.log("Usage: /annox-watch [@mention | off]");
		}
		stop();
		if (arg === "off") return session.log("Stopped watching annox threads.");

		const mention = arg || "@copilot";
		const watch = {};
		current = watch;
		async function fail(error) {
			if (current !== watch) return;
			stop();
			await session.log(`annox watch stopped: ${error}`, { level: "error" }).catch(console.error);
		}

		try {
			const { workspace } = await session.rpc.workspaces.getWorkspace();
			if (current !== watch) return;
			if (!workspace?.cwd) return fail("No local workspace for this session.");
			const child = spawn("annox", ["watch", "--json", "--as", "urn:agent:copilot", "--mention", mention, "--assigned"], {
				cwd: workspace.cwd,
				stdio: ["ignore", "pipe", "pipe"],
			});
			watch.child = child;
			let stderr = "";
			child.stderr.on("data", (chunk) => { stderr = (stderr + chunk).slice(-2000); });
			child.on("error", (error) => void fail(error.message));
			child.on("close", (code) => void fail(stderr.trim() || `exit ${code}`));
			const lines = createInterface({ input: child.stdout });
			async function deliver() {
				for await (const line of lines) {
					if (current !== watch) break;
					const { id } = JSON.parse(line);
					await session.send({
						mode: "enqueue",
						prompt: `Annox thread ${JSON.stringify(id)} changed. Use the annox skill. Set ANNOX_AUTHOR=urn:agent:copilot for every annox command. Read the latest discussion with annox show ID. Answer with annox reply if needed. Propose edits with annox suggest instead of editing the document. Then mark the thread read with annox read ID.`,
					});
				}
			}
			void deliver().catch(fail);
			await session.log(`Watching annox threads for ${mention} in ${workspace.cwd}. Stop with /annox-watch off.`);
		} catch (error) {
			await fail(error);
		}
	}

	return { command, stop };
}
