"""Optional, live tests. Each named agent uses its configured account and can incur charges.

python3 -I tools/test-agents.py target/release/moonship claude codex pi
python3 -I tools/test-agents.py target/release/moonship opencode=provider/model
python3 -I tools/test-agents.py target/release/moonship --team claude codex
"""
import argparse
import json
import os
from pathlib import Path
import secrets
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path)
parser.add_argument("--team", action="store_true", help="ask the first agent to consult the second and delegate a file edit")
parser.add_argument("agents", nargs="+", help="agent or agent=model")
args = parser.parse_args()
exe = args.binary.resolve(strict=True)
if args.team and (len(args.agents) != 2 or "=" in args.agents[1]):
    parser.error("--team takes two names, with the second agent using its default model")


def check(agents):
    with tempfile.TemporaryDirectory(prefix="moonship-live-") as root:
        path = Path(root).resolve()
        work = path / "example"
        work.mkdir()
        env = {k: v for k, v in os.environ.items() if not k.startswith("MOONSHIP_")}
        env.update(MOONSHIP_RUNTIME_DIR=str(path / "run"), MOONSHIP_RESTORE=str(path / "restore"),
                   MOONSHIP_SETTINGS=str(path / "settings"), PWD=str(work))
        for key in ["CLAUDECODE", "CODEX_THREAD_ID", "OSC7577_TOKEN"]:
            env.pop(key, None)

        def run(*words):
            result = subprocess.run([exe, *words], env=env, cwd=work, capture_output=True, text=True, timeout=420)
            if result.returncode:
                raise RuntimeError(f"{agents[0]} {words[0]} exited with {result.returncode}. Check login, model and permissions.")
            return result.stdout.strip()

        def send(command, target, text, *options):
            result = json.loads(run(command, "--parent", parent, "--json", "--timeout", "390", *options, target, text))
            if result["state"] != "answered":
                raise RuntimeError(f"{target} did not answer")
            return result

        token = "ATLAS-" + secrets.token_hex(4).upper()
        agent, _, model = agents[0].partition("=")
        options = ["--model", model] if model else []
        try:
            parent = run("open", "--", "/bin/sleep", "1500")
            available = {a["name"] for a in json.loads(run("agents", "--json"))["programs"] if a["availability"] == "available"}
            if not all(a.partition("=")[0] in available for a in agents):
                raise RuntimeError("An agent is unavailable. Run moonship agents to check the executable paths.")
            if args.team:
                other = agents[1]
                first = send("assign", agent,
                             f"Use the Moonship single JSON object protocol to collaborate with {other}. "
                             f"First ask {other} to remember {token} and reply only READY. "
                             "When you get its reply, assign the SAME @number to write the remembered token to proof.txt "
                             "in the current folder, edit no other file and reply SAVED. Do not use your own file tools. "
                             "After both replies, return FINISHED.", *options)
                helpers = [s.split() for s in run("layout").splitlines() if s.startswith("helper ")]
                assert len(helpers) == 2 and helpers[1][2] == str(first["terminal"])
                transcript = run("read", helpers[1][1], "--all")
                assert "Turn 2" in transcript and "Task" in transcript
            else:
                first = send("ask", agent, f"Remember {token}. Use no tools. Answer only READY.", *options)
                target = f"@{first['terminal']}"
                second = send("ask", target, "Return only the token I asked you to remember. Use no tools.")
                assert token in second["answer"]
                send("assign", target, "Write the remembered token into proof.txt here using a file tool. "
                     "Change nothing else. Reply SAVED after writing.")
                history = json.loads(run("history", first["id"], "--json"))
                assert [t["turn"] for t in history] == [1, 2, 3] and len({t["terminal"] for t in history}) == 1
            assert (work / "proof.txt").read_text().strip() == token
            print(" → ".join(agents), "passed", flush=True)
        finally:
            run("shutdown")


if args.team:
    check(args.agents)
else:
    for name in args.agents:
        check([name])
