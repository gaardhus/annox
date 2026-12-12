"""Exercise the real annox watcher with a simulated Codex queue."""

import json
import os
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path


class CodexWatch(unittest.TestCase):
    def test_delivery(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def annox(*args):
                return subprocess.check_output(["annox", *args], cwd=root)

            annox("init")
            annox("list", "--as", "urn:agent:codex")
            (root / "draft.md").write_text("A draft.\n")
            for body in ["@other ignore", "@codex review this"]:
                result = annox(
                    "comment",
                    "draft.md",
                    "--quote",
                    "draft",
                    "--body",
                    body,
                    "--author",
                    "urn:user:reviewer",
                    "--json",
                )
            thread = json.loads(result)["id"]
            # Simulate a queue failure on the second delivery.
            codex = root / "codex"
            codex.write_text(
                "#!/usr/bin/env python3\n"
                "import json, sys\n"
                "from pathlib import Path\n"
                "if Path('queued').exists(): sys.exit(42)\n"
                "Path('queued').write_text(json.dumps(sys.argv[1:]))\n"
            )
            codex.chmod(0o755)
            env = dict(os.environ, PATH=directory + os.pathsep + os.environ["PATH"])
            with subprocess.Popen(
                [sys.executable, Path(__file__).with_name("watch.py"), "Review draft"],
                cwd=root,
                env=env,
                stderr=subprocess.PIPE,
            ) as process:
                try:
                    queued = root / "queued"
                    for _ in range(100):
                        if queued.exists() and queued.stat().st_size:
                            break
                        self.assertIsNone(process.poll())
                        time.sleep(0.05)
                    *args, message = json.loads(queued.read_text())
                    self.assertEqual(
                        args, ["queue", "--thread", "Review draft", "--message"]
                    )
                    self.assertIn(thread, message)
                    self.assertIn("urn:agent:codex", message)
                    self.assertNotIn("review this", message)
                    annox(
                        "reply", thread, "--body", "Done", "--author", "urn:agent:codex"
                    )
                    time.sleep(3)  # Longer than the two-second settle interval.
                    self.assertIsNone(process.poll())
                    annox(
                        "reply",
                        thread,
                        "--body",
                        "One more thing",
                        "--author",
                        "urn:user:reviewer",
                    )
                    self.assertEqual(process.wait(timeout=8), 1)
                    self.assertIn(b"exit status 42", process.stderr.read())
                finally:
                    if process.poll() is None:
                        process.send_signal(signal.SIGINT)


if __name__ == "__main__":
    unittest.main()
