#!/usr/bin/env python3
"""Decides which CI components run.

A component runs when a file under one of its paths changed (or a global file
changed, or on pushes to main) and it is not listed in .github/known-broken.txt.
Paths cover each component's own directory plus every in-repo crate it builds
against, so an upstream change reruns its consumers.

Usage:
  scripts/ci-plan.py --all              # every component not known broken
  scripts/ci-plan.py --base <git-ref>   # components touched since <ref>
  scripts/ci-plan.py --files <path>...  # components these paths touch

In GitHub Actions the plan is also written to $GITHUB_OUTPUT and the step summary.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
KNOWN_BROKEN = REPO / ".github" / "known-broken.txt"

# A change to any of these reruns everything.
GLOBAL = [
    ".github/",
    "Cargo.toml",
    "Cargo.lock",
    "programs/common/revert/",
    "rust-toolchain.toml",
    ".cargo/",
    "clippy.toml",
    "Makefile",
    "flake.nix",
    "flake.lock",
    "scripts/ci-plan.py",
]

PROGRAM_SHARED = ["tools/", "scripts/build-guests.sh", "scripts/build-guests.Dockerfile", ".dockerignore"]


def program(name, *deps):
    """deps: other program directories whose core crate this program uses."""
    methods = name.replace("_", "-") + "-methods"
    return {
        "kind": "program",
        "name": name,
        "crates": f"-p {name}_core -p {name}_program -p {methods}",
        "test_crates": f"-p {name}_core -p {name}_program",
        "paths": [f"programs/{name}/", f"artifacts/{name}-idl.json", *PROGRAM_SHARED]
        + [f"programs/{d}/core/" for d in deps],
    }


def module(name, *paths):
    return {
        "kind": "module",
        "name": name,
        "crate": f"{name}_ffi",
        "paths": [f"modules/{name}/", *paths],
    }


def app(name, *paths, label=None, package=None):
    """An app's C++ and QML unit tests; `label` names its CI job when `name` doesn't say what
    it is. With a package, the job also builds the app (its C++ against the modules'
    generated SDK) as that root flake package."""
    entry = {
        "kind": "app",
        "name": name,
        "label": label or name,
        "paths": [
            *paths, "scripts/test-apps.sh", "scripts/check-app-outputs.sh",
            "tools/wallet-idl-decoder/", "artifacts/token-idl.json", "artifacts/amm-idl.json",
        ],
    }
    if package:
        entry["package"] = package
    return entry


def e2e_suite(name):
    """The file of the suite <name>: e2e/suites/<name>.sh, or a module suite,
    modules/<module>/tests/e2e/<name>.sh."""
    found = [REPO / "e2e" / "suites" / f"{name}.sh", *REPO.glob(f"modules/*/tests/e2e/{name}.sh")]
    found = [f for f in found if f.exists()]
    if len(found) != 1:
        sys.exit(f"e2e suite {name}: expected one file, found {[str(f.relative_to(REPO)) for f in found]}")
    return found[0]


def e2e(name):
    """A suite in e2e/suites, named after the program it tests, with -private for its private
    calls; or a module suite in modules/<module>/tests/e2e, named <program>-module. Its
    `# Programs:` header line names the programs it deploys, whose guests the job builds."""
    suite = e2e_suite(name)
    text = suite.read_text()
    programs = [
        p
        for line in text.splitlines()
        if line.startswith("# Programs: ")
        for p in line.removeprefix("# Programs: ").split()
    ]
    if not programs:
        sys.exit(f"{suite.relative_to(REPO)}: no '# Programs:' line")
    # The tools the suite checks for in its e2e_init line, of those the job sets up on request.
    tools = re.search(r"^e2e_init\b(.*)$", text, re.MULTILINE)
    tools = tools.group(1).split() if tools else []
    # A module suite also reruns on a change to its module. Judged inside the repo: the
    # checkout's own path may contain a `modules` directory.
    relative = suite.relative_to(REPO)
    module = relative.parts[1] if relative.parts[0] == "modules" else None
    module_paths = [f"modules/{module}/"] if module else []
    # The job label says how the suite drives the chain: a module suite through logoscore, the
    # others through the spel CLI.
    if module:
        label = f"logoscore → {module}_module"
    elif name.endswith("-private"):
        label = f"spel-cli → {name.removesuffix('-private')} (private)"
    else:
        label = f"spel-cli → {name}"
    return {
        "kind": "e2e",
        "name": name,
        "label": label,
        "programs": " ".join(programs),
        # Whether the job sets up Rust or Nix: a suite that runs cargo or nix lists it in its
        # e2e_init line.
        "cargo": "cargo" in tools,
        "nix": "nix" in tools,
        "paths": ["e2e/run.sh", "e2e/lib/", "e2e/build-tools.sh", str(suite.relative_to(REPO)), *PROGRAM_SHARED]
        + module_paths
        + [path for p in programs for path in (f"programs/{p}/", f"artifacts/{p}-idl.json")],
    }


COMPONENTS = [
    program("token"),
    program("nft"),
    program("twap_oracle"),
    program("amm", "token", "twap_oracle"),
    program("ata", "token", "nft"),
    program("stablecoin", "token", "twap_oracle"),
    program("token_mint_authority", "token"),
    module("amm", "programs/amm/core/", "programs/token/core/", "programs/twap_oracle/core/"),
    module("oracle", "programs/twap_oracle/core/"),
    module("stablecoin", "programs/stablecoin/core/", "programs/token/core/", "programs/twap_oracle/core/"),
    module("token", "programs/token/core/"),
    module("nft", "programs/nft/core/"),
    # Its contract tests run WalletControl against each app's QtRO backend contract.
    app(
        "wallet",
        "apps/shared/wallet/",
        "apps/amm/src/AmmUiBackend.rep",
        "apps/token/src/TokenUiBackend.rep",
        label="shared wallet",
    ),
    app("amm", "apps/amm/", "apps/shared/wallet/", "modules/amm/"),
    app(
        "token",
        "apps/token/",
        "apps/shared/wallet/",
        "modules/token/",
        "modules/nft/",
        package="token-ui",
    ),
    e2e("token"),
    e2e("token-private"),
    e2e("nft"),
    e2e("nft-private"),
    e2e("token_mint_authority"),
    e2e("token_mint_authority-private"),
    e2e("nft-module"),
    e2e("token-module"),
    e2e("oracle-module"),
    {
        "kind": "single",
        "name": "integration",
        # token_ffi.rs, nft_ffi.rs, oracle_ffi.rs and the stablecoin tests run the modules' FFI
        # plans through the guests.
        "paths": [
            "programs/",
            "modules/token/ffi/",
            "modules/nft/ffi/",
            "modules/oracle/ffi/",
            "modules/stablecoin/ffi/",
        ],
    },
    {
        "kind": "single",
        "name": "benchmark",
        # It runs the TWAP guest, through twap-oracle-methods.
        "paths": ["programs/benchmark/", "programs/twap_oracle/"],
    },
    {"kind": "single", "name": "tools", "paths": ["tools/", "artifacts/token-idl.json", "artifacts/amm-idl.json"]},
    {
        "kind": "single",
        "name": "lez-core-version",
        "paths": [
            "apps/",
            "modules/",
            "scripts/check-lez-core-version.sh",
        ],
    },
]


def component_id(c):
    return c["name"] if c["kind"] == "single" else f"{c['kind']}:{c['name']}"


def read_known_broken():
    if not KNOWN_BROKEN.exists():
        return {}
    entries = {}
    for line in KNOWN_BROKEN.read_text().splitlines():
        entry, _, reason = line.partition("#")
        entry = entry.strip()
        if entry:
            entries[entry] = reason.strip()
    unknown = set(entries) - {component_id(c) for c in COMPONENTS}
    if unknown:
        valid = ", ".join(component_id(c) for c in COMPONENTS)
        sys.exit(f"{KNOWN_BROKEN.name}: unknown component(s) {sorted(unknown)}; valid: {valid}")
    return entries


def check_coverage():
    """Fails if a program, module or e2e suite has no component, so it can't go untested."""
    registered = {(c["kind"], c["name"]) for c in COMPONENTS}
    found = {("program", p.parent.parent.parent.name) for p in REPO.glob("programs/*/methods/guest/Cargo.toml")}
    # The integration component covers its test guests.
    found.discard(("program", "integration_tests"))
    found |={("module", p.parent.parent.name) for p in REPO.glob("modules/*/ffi/Cargo.toml")}
    found |= {("e2e", p.stem) for p in [*REPO.glob("e2e/suites/*.sh"), *REPO.glob("modules/*/tests/e2e/*.sh")]}
    missing = sorted(f"{kind}:{name}" for kind, name in found - registered)
    if missing:
        sys.exit(f"No CI component for {missing}; add it to COMPONENTS in scripts/ci-plan.py")


def e2e_pins():
    """The LEZ and spel tags the e2e jobs build: those Cargo.toml pins lee_core and spel-attrs at."""
    deps = tomllib.loads((REPO / "Cargo.toml").read_text())["workspace"]["dependencies"]
    return {"e2e-lez": deps["lee_core"]["tag"], "e2e-spel": deps["spel-attrs"]["tag"]}


def changed_files(base):
    out = subprocess.run(
        ["git", "diff", "--name-only", f"{base}...HEAD"],
        cwd=REPO,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return [f for f in out.splitlines() if f]


def touches(files, paths):
    return any(f == p or (p.endswith("/") and f.startswith(p)) for f in files for p in paths)


def main():
    parser = argparse.ArgumentParser()
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--all", action="store_true")
    group.add_argument("--base")
    group.add_argument("--files", nargs="+")
    args = parser.parse_args()

    check_coverage()
    known_broken = read_known_broken()
    files = None if args.all else args.files or changed_files(args.base)
    run_all = files is None or touches(files, GLOBAL)

    selected, skipped_broken = [], []
    for c in COMPONENTS:
        if not (run_all or touches(files, c["paths"])):
            continue
        if component_id(c) in known_broken:
            skipped_broken.append(component_id(c))
        else:
            selected.append(c)

    def matrix(kind):
        return [{k: v for k, v in c.items() if k not in ("kind", "paths")} for c in selected if c["kind"] == kind]

    outputs = {
        "programs": json.dumps(matrix("program")),
        "modules": json.dumps(matrix("module")),
        "apps": json.dumps(matrix("app")),
        "e2e": json.dumps(matrix("e2e")),
        # The guests the selected suites deploy, built once for all of them.
        "e2e-programs": " ".join(dict.fromkeys(p for c in matrix("e2e") for p in c["programs"].split())),
        **e2e_pins(),
    }
    singles = {c["name"] for c in selected if c["kind"] == "single"}
    for c in COMPONENTS:
        if c["kind"] == "single":
            outputs[c["name"]] = json.dumps(c["name"] in singles)

    for key, value in outputs.items():
        print(f"{key}={value}")

    summary = ["## CI plan", ""]
    summary.append("Running: " + (", ".join(component_id(c) for c in selected) or "nothing"))
    for cid in skipped_broken:
        reason = known_broken[cid]
        summary.append(f"- Skipped `{cid}` (known broken{': ' + reason if reason else ''})")
        print(f"::warning title=Known broken::{cid} skipped{': ' + reason if reason else ''}")

    if gh_output := os.environ.get("GITHUB_OUTPUT"):
        with open(gh_output, "a") as fh:
            for key, value in outputs.items():
                fh.write(f"{key}={value}\n")
    if gh_summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(gh_summary, "a") as fh:
            fh.write("\n".join(summary) + "\n")
    else:
        print("\n".join(summary), file=sys.stderr)


if __name__ == "__main__":
    main()
