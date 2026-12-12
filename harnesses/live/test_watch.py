import json
import os
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

from acp import ACP, permission
from watch import Antigravity


class Protocol(unittest.TestCase):
    def test_permission_requires_explicit_one_time_approval(self):
        params = {
            "toolCall": {"title": "test"},
            "options": [
                {"kind": "allow_once", "optionId": "once"},
                {"kind": "allow_always", "optionId": "always"},
            ],
        }
        with patch("sys.stdin") as stdin, patch("sys.stderr"):
            stdin.isatty.return_value = True
            stdin.readline.side_effect = ["\n", "y\n"]
            self.assertEqual(permission(params), {"outcome": "cancelled"})
            self.assertEqual(
                permission(params), {"outcome": "selected", "optionId": "once"}
            )
            stdin.isatty.return_value = False
            self.assertEqual(permission(params), {"outcome": "cancelled"})

    def test_failed_turn_stops_delivery(self):
        with self.assertRaisesRegex(RuntimeError, "blocked"):
            Antigravity().receive(
                {"event": "result", "result": {"status": "ERROR", "error": "blocked"}},
                None,
            )
        acp = ACP(["agent"])
        acp.start(lambda request: None)
        with self.assertRaisesRegex(RuntimeError, "authentication"):
            acp.receive(
                {"id": 1, "error": {"message": "authentication required"}}, None
            )


class Live(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.annox("init")
        (self.root / "draft.md").write_text("Draft.\n")

    def annox(self, *args):
        return subprocess.check_output(["annox", *args], cwd=self.root)

    def run_agent(self, name, executable, script):
        author = f"urn:agent:{name}"
        self.annox("list", "--as", author)
        ids = []
        for body in ["@other ignore", f"@{name} first", f"@{name} second"]:
            result = self.annox(
                "comment",
                "draft.md",
                "--quote",
                "Draft",
                "--body",
                body,
                "--author",
                "urn:user:test",
                "--json",
            )
            ids.append(json.loads(result)["id"])
        fake = self.root / executable
        fake.write_text(
            """#!/usr/bin/env python3
import json, os, sys
def send(value):
    print(json.dumps(value), flush=True)
def receive():
    return json.loads(input())
def record(prompt):
    with open("turns", "a") as out:
        print(json.dumps([os.environ["ANNOX_AUTHOR"], prompt]), file=out)
"""
            + script
        )
        fake.chmod(0o755)
        env = dict(os.environ, PATH=str(self.root) + os.pathsep + os.environ["PATH"])
        with subprocess.Popen(
            [sys.executable, Path(__file__).with_name("watch.py"), name],
            cwd=self.root,
            env=env,
            stdin=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
        ) as child:
            try:
                for _ in range(100):
                    if child.poll() is not None:
                        self.fail(child.stderr.read().decode())
                    turns = self.root / "turns"
                    if turns.exists() and len(turns.read_text().splitlines()) >= 2:
                        break
                    time.sleep(0.05)
                lines = turns.read_text().splitlines()
                self.assertEqual(len(lines), 2)
                for line in lines:
                    identity, prompt = json.loads(line)
                    self.assertEqual(identity, author)
                    self.assertIn(author, prompt)
                for thread in ids[1:]:
                    self.assertIn(thread, str(lines))
                self.assertNotIn(ids[0], str(lines))
            finally:
                if child.poll() is None:
                    child.send_signal(signal.SIGINT)
                    child.wait(timeout=6)

    def test_acp(self):
        for name, executable in [("gemini", "gemini"), ("cursor", "cursor-agent")]:
            with self.subTest(name=name):
                (self.root / "turns").unlink(missing_ok=True)
                self.run_agent(
                    name,
                    executable,
                    """
assert sys.argv[1:] == (["--acp"] if sys.argv[0].endswith("gemini") else ["acp"])
def respond(method, result):
    request = receive()
    assert request["method"] == method
    send({"jsonrpc":"2.0","id":request["id"],"result":result})
    return request["params"]
assert respond("initialize", {"protocolVersion":1,"authMethods":[{"id":"cursor_login"}]})["protocolVersion"] == 1
if sys.argv[0].endswith("cursor-agent"):
    assert respond("authenticate", {})["methodId"] == "cursor_login"
assert respond("session/new", {"sessionId":"review"})["cwd"] == os.getcwd()
for i in range(2):
    prompt = receive()
    assert prompt["method"] == "session/prompt"
    assert prompt["params"]["sessionId"] == "review"
    send({"jsonrpc":"2.0","id":42,"method":"session/request_permission",
          "params":{"sessionId":"review","toolCall":{"title":"write"},
                    "options":[{"kind":"allow_always","optionId":"yes"},{"kind":"reject_once","optionId":"no"}]}})
    answer = receive()
    assert answer["id"] == 42 and answer["result"]["outcome"]["optionId"] == "no"
    record(prompt["params"]["prompt"][0]["text"])
    send({"jsonrpc":"2.0","id":prompt["id"],"result":{"stopReason":"end_turn"}})
receive()
""",
                )

    def test_antigravity(self):
        self.run_agent(
            "antigravity",
            "agy",
            """
import select
assert sys.argv[1:] == ["--input-format","stream-json","--output-format","stream-json"]
send({"event":"init"})
for i in range(2):
    request = receive()
    assert request["event"] == "user"
    send({"event":"step_update"})
    assert not select.select([sys.stdin], [], [], 0.1)[0]
    record(request["message"]["content"])
    send({"event":"result","result":{"status":"SUCCESS"}})
receive()
""",
        )


if __name__ == "__main__":
    unittest.main()
