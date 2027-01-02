"""Decides which jobs of ci.yml a commit needs, and prints them as outputs of a step.

It compares with the newest ancestor that CI found good, not with the previous push: that one
may have been cancelled or have failed, and what it changed would never be tested.
Each job names what does NOT matter for it. A file that nobody thought of runs everything.

Usage: changes.py <base commit, or nothing to run everything>
       changes.py --test
"""

import json
import re
import subprocess
import sys

# Read by nobody but people
PEOPLE = r"(CLAUDE|README|SECURITY)\.md|LICENSE|\.mcp\.json|\.gitignore|\.dockerignore|scripts/.*"
# Shown by the website. contracts/test.ts compiles the examples of DAPPS.md
PAGES = r"docs/(?!DAPPS\.md).*|kips/.*|sdk/README\.md"
# What people write, and everything that no Rust program has inside
NOT_RUST = (
    rf"{PEOPLE}|docs/.*|kips/.*|deploy/.*|web/(?!static/network\.json).*|dashboard/(?!dist/).*"
    r"|sdk/(?!wasm/).*|contracts/(?!build/).*"
)
IGNORED = {
    "rust": NOT_RUST,
    # Links in the docs lead to files of the whole repository, so a move can break them
    "web": r"CLAUDE\.md|\.mcp\.json|\.gitignore|\.dockerignore",
    "install": rf"(?!deploy/|web/static/install\.sh)({NOT_RUST})",
    "spikes": rf"{NOT_RUST}|(node|bench|wasm|chain|consensus|net|sdk|contracts|dashboard)/.*|web/static/.*",
}
# For the browsers. With only pages changed, the part that reads them is enough
NOT_BROWSERS = (
    rf"{PEOPLE}|deploy/.*|spikes/.*|bench/.*|web/static/(install\.sh|release\.json)"
    r"|(core|chain|node)/tests/.*"
)

KISINODE = "target/release/kisinode"
# About as long each. The scripts divide their parts themselves, so that none is forgotten
BROWSERS = [
    *({"name": f"wallet {n}/3", "run": f"bun web/tests/browsers.js {KISINODE} '' {n}/3"} for n in (1, 2, 3)),
    *({"name": f"kit {n}/2", "run": f"bun web/tests/kit.js {KISINODE} '' {n}/2"} for n in (1, 2)),
    {
        "name": "contracts and dashboard",
        "run": f"(cd contracts && bun install --frozen-lockfile && bun run check && bun test.ts ../{KISINODE})"
        f" && bun dashboard/browser.js {KISINODE}",
    },
]
ONLY_PAGES = [{"name": "pages", "run": f"bun web/tests/browsers.js {KISINODE} '' landing"}]


def decide(files):
    """`None` if nothing is known about the changes."""

    def needed(ignored):
        return files is None or any(not re.fullmatch(ignored, file) for file in files)

    jobs = {job: needed(ignored) for job, ignored in IGNORED.items()}
    if needed(rf"{NOT_BROWSERS}|{PAGES}"):
        browsers = BROWSERS
    else:
        browsers = ONLY_PAGES if needed(NOT_BROWSERS) else []
    return {**jobs, "browsers": browsers}


def test():
    def jobs(*files):
        found = decide(files)
        found["browsers"] = len(found["browsers"])
        return " ".join(f"{job}:{found[job]}" if job == "browsers" else job for job in found if found[job])

    every = f"rust web install spikes browsers:{len(BROWSERS)}"
    cases = {
        (): "",
        (".github/workflows/ci.yml",): every,
        ("something/new.rs",): every,
        ("Cargo.lock",): every,
        ("rust-toolchain.toml",): every,
        ("core/src/lib.rs",): every,
        ("web/src/app.html",): "web browsers:6",
        ("web/package.json",): "web browsers:6",
        ("web/static/network.json",): "rust web install browsers:6",
        ("web/static/install.sh", "web/static/release.json"): "web install",
        ("deploy/test-install.sh",): "web install",
        ("docs/guide/en/send.md", "kips/kip-21.md"): "web browsers:1",
        ("docs/DAPPS.md",): "web browsers:6",
        ("docs/PLAN.md", "web/src/app.html"): "web browsers:6",
        ("CLAUDE.md",): "",
        ("README.md",): "web",
        ("contracts/build/Token.json",): "rust web install browsers:6",
        ("contracts/src/Token.sol",): "web browsers:6",
        ("dashboard/dist/index.html",): "rust web install browsers:6",
        ("dashboard/src/Login.svelte",): "web browsers:6",
        ("sdk/src/index.ts",): "web browsers:6",
        ("sdk/wasm/src/lib.rs",): "rust web install browsers:6",
        ("node/tests/cli.rs",): "rust web install",
        ("node/src/main.rs",): "rust web install browsers:6",
        ("chain/src/node.rs",): "rust web install browsers:6",
        ("spikes/webrtc/src/lib.rs",): "rust web install spikes",
    }
    for files, wanted in cases.items():
        assert jobs(*files) == wanted, f"{files}: {jobs(*files)!r} instead of {wanted!r}"
    assert all(decide(None).values())


if sys.argv[1:] == ["--test"]:
    test()
else:
    changed = None
    if base := "".join(sys.argv[1:]):
        # Without looking for renames, both names of a moved file are listed
        command = ["git", "diff", "--no-renames", "--name-only", "-z", base, "HEAD"]
        changed = [file for file in subprocess.check_output(command, text=True).split("\0") if file]
    for job, value in decide(changed).items():
        print(f"{job}={json.dumps(value)}")
