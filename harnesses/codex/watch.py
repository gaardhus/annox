"""Queue annox mentions in an existing local Codex session."""

import argparse
import json
import subprocess
import sys


def watch(session):
    command = [
        "annox",
        "watch",
        "--json",
        "--as",
        "urn:agent:codex",
        "--mention",
        "@codex",
        # Assigning a thread to the agent hands it over, mention or not.
        "--assigned",
    ]
    with subprocess.Popen(command, stdout=subprocess.PIPE, encoding="utf-8") as watcher:
        try:
            for line in watcher.stdout:
                # Fetch the current thread at turn time. A whole discussion can also
                # exceed the OS limit for a single command-line argument.
                thread = json.loads(line)["id"]
                message = (
                    f"Annox review thread {json.dumps(thread)} changed. Use the annox skill. "
                    "Set ANNOX_AUTHOR=urn:agent:codex for every annox command. "
                    "Read the thread with annox show ID. If it still needs an answer, "
                    "use annox reply and propose edits with annox suggest instead of "
                    "editing the document. Then mark it read with annox read ID."
                )
                subprocess.run(
                    ["codex", "queue", "--thread", session, "--message", message],
                    stdin=subprocess.DEVNULL,
                    check=True,
                )
            return watcher.wait()
        finally:
            if watcher.poll() is None:
                watcher.terminate()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("session", help="Codex session UUID or exact name")
    try:
        sys.exit(watch(parser.parse_args().session))
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"annox Codex watcher stopped: {error}")
