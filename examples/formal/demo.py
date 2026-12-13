"""Run the Aviary proofs and check that each planted fault is detected."""

import os
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOOLS = HERE.parents[1] / "target" / "formal-tools"


def run(name, command, expected=None, status=0):
    print(f"\n--- {name} ---", flush=True)
    result = subprocess.run(command, cwd=HERE, text=True, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT)
    log = TOOLS / f"{name}.log"
    log.write_text(result.stdout)
    if result.returncode != status or (expected and expected not in result.stdout):
        print(result.stdout)
        raise SystemExit(f"Unexpected result for {name}. See {log}")
    if name == "broken":
        previous, incoming = re.findall(r"^\s*// (\d+)$", result.stdout, re.MULTILINE)
        print(f"previous = {previous}, incoming = {incoming}, last write wins = {incoming}")
    for line in result.stdout.splitlines():
        if line.startswith(("State ", "Error: Invariant", "VERIFICATION:",
                            "Failed Checks:", "Model checking completed")):
            print(line.split(" line ")[0].rstrip(">").replace("<", ""))
        elif "distinct states found" in line and status == 0:
            print(line)
    if status:
        print("Expected counterexample confirmed.")


def main():
    TOOLS.mkdir(parents=True, exist_ok=True)
    local = TOOLS / "bin" / "kani"
    if local.exists():
        os.environ.setdefault("KANI_HOME", str(TOOLS / "kani"))
    kani = [str(local) if local.exists() else "kani", "seen.rs", "--harness"]
    run("broken", kani + ["broken_last_write_wins", "-Z", "concrete-playback", "--concrete-playback=print"],
        "a late acknowledgment cannot move seen backward", 1)
    for proof in ["guarded_update", "retry_and_reordering"]:
        run(proof, kani + [proof], "VERIFICATION:- SUCCESSFUL")

    jar = os.environ.get("TLA2TOOLS", str(TOOLS / "tla2tools.jar"))
    tlc = ["java", "-XX:+UseParallelGC", "-cp", jar, "tlc2.TLC",
           "-metadir", str(TOOLS / "states"), "-config"]
    for fault, invariant in [("early", "DurableReplies"), ("forget", "AtMostOne"),
                             ("overwrite", "OriginalPreserved")]:
        run(fault, tlc + [f"{fault}.cfg", "Submission.tla"],
            f"Invariant {invariant} is violated", 12)
    run("none", tlc + ["none.cfg", "Submission.tla"], "No error has been found")
    print(f"\nAll checks passed. Full traces in {TOOLS}")


if __name__ == "__main__":
    main()
