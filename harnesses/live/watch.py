"""Follow annox threads in a dedicated local agent session."""

import argparse
import json
import os
import re
import signal
import subprocess
import sys
from contextlib import ExitStack
from queue import Queue
from threading import Thread

from acp import ACP


class Antigravity:
    command = ("agy", "--input-format", "stream-json", "--output-format", "stream-json")

    def start(self, send):
        pass  # agy sends init without a handshake.

    def receive(self, message, send):
        event = message["event"]
        if event == "init":
            return True
        if event == "result":
            result = message["result"]
            if result["status"] != "SUCCESS":
                raise RuntimeError(result.get("error") or result["status"])
            print(result.get("response", ""), flush=True)
            return True
        if event == "error":
            raise RuntimeError(message)

    def prompt(self, text):
        return {"event": "user", "message": {"content": text}}


def stop(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=3)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()


def forward(source, stream, events):
    # Keep draining both pipes even during long agent turns.
    try:
        for line in stream:
            events.put((source, line))
    finally:
        events.put((source, None))


def watch(name, agent, mention):
    author = f"urn:agent:{name}"
    env = dict(os.environ, ANNOX_AUTHOR=author, ANNOX_AUTHOR_NAME=name)
    events = Queue()
    with ExitStack() as stack:

        def launch(source, command, stdin):
            child = stack.enter_context(
                subprocess.Popen(command, stdin=stdin, stdout=subprocess.PIPE, env=env)
            )
            stack.callback(stop, child)
            reader = Thread(
                target=forward, args=(source, child.stdout, events), daemon=True
            )
            reader.start()
            return child

        launch(
            "annox",
            ["annox", "watch", "--json", "--as", author, "--mention", mention, "--assigned"],
            subprocess.DEVNULL,
        )
        process = launch(name, agent.command, subprocess.PIPE)

        def send(message):
            process.stdin.write(json.dumps(message).encode() + b"\n")
            process.stdin.flush()

        agent.start(send)
        ready = False
        started = False
        # Coalesce repeated changes while busy. The agent fetches the latest thread.
        pending = {}
        while True:
            source, line = events.get()
            if line is None:
                raise RuntimeError(f"{source} stopped unexpectedly")
            message = json.loads(line)
            if source == "annox":
                pending[message["id"]] = None
            elif agent.receive(message, send):
                if not started:
                    print(
                        f"{name} session ready. Watching for {mention}.",
                        file=sys.stderr,
                    )
                    started = True
                ready = True
            if ready and pending:
                thread = next(iter(pending))
                del pending[thread]
                ready = False
                text = (
                    f"Annox review thread {json.dumps(thread)} changed. Use the annox skill. "
                    f"Set ANNOX_AUTHOR={author} for every annox command. "
                    "Check annox list --unread --json for this ID. If present, read it with annox show ID and "
                    "answer with annox reply as needed. Propose edits with annox suggest "
                    "instead of editing the document. Mark the thread read with annox read ID only after handling it. "
                    "If blocked, explain why and leave the thread unread."
                )
                send(agent.prompt(text))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "agent", help="antigravity, gemini, cursor, or a name for --acp"
    )
    parser.add_argument("--mention", help="Text to follow instead of @AGENT")
    parser.add_argument(
        "--acp", nargs=argparse.REMAINDER, help="ACP executable and arguments"
    )
    args = parser.parse_args()
    if not re.fullmatch(r"[a-z][a-z0-9-]*", args.agent) or args.agent == "annox":
        parser.error(
            "Use a lowercase agent name with letters, digits and hyphens, excluding annox"
        )
    if args.acp is not None:
        if not args.acp:
            parser.error("--acp requires a command")
        agent = ACP(args.acp)
    elif args.agent == "antigravity":
        agent = Antigravity()
    elif args.agent == "gemini":
        agent = ACP(["gemini", "--acp"])
    elif args.agent == "cursor":
        agent = ACP(["cursor-agent", "acp"], auth_method="cursor_login")
    else:
        parser.error("Specify --acp COMMAND for this agent")
    watch(args.agent, agent, args.mention or "@" + args.agent)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, RuntimeError, ValueError, KeyError) as error:
        sys.exit(f"annox watcher stopped: {error}")
