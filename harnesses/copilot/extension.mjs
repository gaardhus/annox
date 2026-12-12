import { joinSession } from "@microsoft/copilot-sdk/extension";
import { createWatch } from "./watch.mjs";

const watch = createWatch(() => session);
const session = await joinSession({
	interaction: {
		commands: [{
			name: "annox-watch",
			description: "Watch annox threads mentioning @copilot, or use /annox-watch off",
			handler: ({ args }) => watch.command(args.trim()),
		}],
	},
	hooks: { onSessionEnd: watch.stop },
});

process.on("exit", watch.stop);
process.on("SIGTERM", () => process.exit(0));
