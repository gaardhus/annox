"""Run the shipped Zed task commands against the annox binary on PATH."""

import json
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

TASKS = {
    t["label"]: t
    for t in json.loads(Path(__file__).with_name("tasks.json").read_text())
}


def test_tasks():
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        document = root / "draft $1.md"
        quote = '--test "$(echo xyz)"'
        document.write_text(f"{quote}\nrepeat repeat\n")
        env = dict(
            os.environ,
            HOME=tmp,
            XDG_CONFIG_HOME=tmp,
            ANNOX_AUTHOR="urn:test:zed",
            GIT_AUTHOR_NAME="Tester",
            GIT_AUTHOR_EMAIL="test@example.org",
            GIT_COMMITTER_NAME="Tester",
            GIT_COMMITTER_EMAIL="test@example.org",
        )

        def run(*args, stdin="", extra=None, success=True):
            result = subprocess.run(
                args,
                check=False,
                cwd=root,
                env={**env, **(extra or {})},
                input=stdin,
                capture_output=True,
                text=True,
            )
            assert (result.returncode == 0) == success, (
                args,
                result.stdout,
                result.stderr,
            )
            return result.stdout

        def task(name, stdin="", selection=quote, success=True):
            task = TASKS["annox: " + name]
            values = {"$ZED_FILE": str(document), "$ZED_SELECTED_TEXT": selection}
            extra = {key: values[value] for key, value in task.get("env", {}).items()}
            return run(
                task["shell"]["program"],
                "-c",
                task["command"],
                stdin=stdin,
                extra=extra,
                success=success,
            )

        run("git", "init", "-q")
        run("annox", "init")
        task("highlight selection", selection="repeat", success=False)
        task("comment on selection", "Question?\n")
        [comment] = json.loads(run("annox", "list", "--json"))
        assert comment["body"] == "Question?"
        task("reply", comment["id"] + "\nAnswer.\n")
        task("highlight selection")
        task("suggest replacement", "--new text\n")
        # Tags: a new one is declared on the way, with a description.
        task("tag thread", comment["id"] + "\n#lemma\nCites a lemma\n")
        tags = json.loads(run("annox", "tags", "--json"))
        assert tags["declared"]["lemma"]["description"] == "Cites a lemma", tags
        task("tag thread", comment["id"] + "\n-lemma\n")
        task("tag thread", comment["id"] + "\nlemma\n")
        task("tag thread", "nope\nlemma\n", success=False)
        [tagged] = json.loads(run("annox", "list", "--json", "--tag", "lemma"))
        assert tagged["id"] == comment["id"]

        # Links, to the highlight, then away again.
        highlight = next(
            a for a in json.loads(run("annox", "list", "--json")) if a["body"] is None
        )
        task("link threads", f"{comment['id']}\n{highlight['id']}\n")
        assert highlight["id"] in task("linked threads", comment["id"] + "\n")
        task("link threads", f"{highlight['id']}\n-{comment['id']}\n")
        assert json.loads(run("annox", "list", "--json", "--linked", comment["id"])) == []

        # Assignees: someone new is declared on the way, by author id, and
        # an empty id declares you.
        task("assign thread", comment["id"] + "\nbob\nmailto:bob@example.org\n")
        task("assign thread", comment["id"] + "\n@me\n\n")
        assert comment["id"] in task("assigned to me")
        [assigned] = json.loads(run("annox", "list", "--json", "--assignee", "bob"))
        assert [p["id"] for p in assigned["assignees"]] == ["mailto:bob@example.org", "urn:test:zed"]
        task("assign thread", comment["id"] + "\n-bob\n")
        assert json.loads(run("annox", "list", "--json", "--assignee", "bob")) == []

        listing = task("list annotations")
        for text in [quote, "Answer.", "--new text", "highlighted"]:
            assert text in listing, listing
        task("commit annotations", "n\n", success=False)
        task("commit annotations", "y\n")
        files = run("git", "ls-files").splitlines()
        assert files and all(path.startswith(".annox/") for path in files), files


if __name__ == "__main__":
    test_tasks()
