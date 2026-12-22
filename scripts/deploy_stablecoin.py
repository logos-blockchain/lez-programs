#!/usr/bin/env python3
"""Run scripts/deploy-stablecoin.sh with a channel-scoped, resumable deployment."""

import argparse
import base64
import fcntl
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path
from urllib import error, parse, request

ROOT = Path(__file__).resolve().parent.parent
PROGRAMS = {"TOKEN": "token", "TWAP": "twap_oracle", "STABLECOIN": "stablecoin"}
ONE = 10**27
NUMBERS = {
    "STABLECOIN_STABILITY_FEE_PER_MS": (ONE, ONE + 21_965_000_000_000_000),
    "STABLECOIN_PROPORTIONAL_GAIN": (0, 1000 * ONE),
    "STABLECOIN_INTEGRAL_GAIN": (0, ONE),
    "STABLECOIN_MINIMUM_COLLATERALIZATION_RATIO": (11 * ONE // 10, 10 * ONE),
    "STABLECOIN_MINIMUM_MS_BETWEEN_RATE_UPDATES": (1, 86_400_000),
    "STABLECOIN_MAXIMUM_ORACLE_PRICE_AGE_MS": (1, 86_400_000),
    "STABLECOIN_INITIAL_REDEMPTION_PRICE": (10**9, 2**127 - 1),
    "STABLECOIN_MINIMUM_DEBT_AMOUNT": (1, 2**128 - 1),
    "STABLECOIN_DEBT_CEILING": (1, 2**128 - 1),
    "COLLATERAL_SUPPLY": (1, 2**128 - 1),
    "STABLECOIN_ORACLE_INITIAL_PRICE": (1, 2**128 - 1),
    "STABLECOIN_ORACLE_WINDOW_DURATION": (2048, 2**64 - 1),
}
ACCOUNTS = {
    "STABLECOIN_ADMIN", "STABLECOIN_FREEZE_AUTHORITY", "STABLECOIN_ORACLE_SOURCE",
    "COLLATERAL_DEFINITION", "COLLATERAL_HOLDING", "COLLATERAL_MINT_AUTHORITY",
    "MARKET_PRICE_ORACLE_ID",
}
NAMES = {"STABLECOIN_NAME", "COLLATERAL_NAME"}


class DeploymentError(Exception):
    """An actionable bootstrap failure."""


def atomic_write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False) as output:
        temporary = Path(output.name)
        try:
            output.write(text)
            output.flush()
            os.fsync(output.fileno())
            os.replace(temporary, path)
        finally:
            temporary.unlink(missing_ok=True)


def endpoint(connection):
    connection = dict(connection)
    url = parse.urlsplit(connection["sequencer_addr"])
    if url.scheme not in ("http", "https") or not url.hostname or url.fragment:
        raise DeploymentError("Sequencer must be an HTTP(S) URL without a fragment")
    if url.username is not None:
        connection["basic_auth"] = {
            "username": parse.unquote(url.username),
            "password": parse.unquote(url.password or ""),
        }
    connection["sequencer_addr"] = parse.urlunsplit(
        url._replace(netloc=url.netloc.rsplit("@", 1)[-1])
    )
    return connection


class NoRedirect(request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        # A deployment must stay on the selected endpoint, including its auth.
        return None


def channel_id(connection):
    method = "getChannelId"
    body = json.dumps(
        {"jsonrpc": "2.0", "id": 1, "method": method, "params": []}
    )
    headers = {"Content-Type": "application/json"}
    auth = connection.get("basic_auth")
    if auth:
        credentials = f"{auth['username']}:{auth.get('password') or ''}"
        headers["Authorization"] = (
            "Basic " + base64.b64encode(credentials.encode()).decode()
        )
    req = request.Request(connection["sequencer_addr"], body.encode(), headers)
    try:
        with request.build_opener(NoRedirect).open(req, timeout=15) as response:
            result = json.load(response)
    except (error.URLError, OSError, ValueError) as exc:
        # Do not include URLs or credentials from the connection in errors.
        raise DeploymentError(
            f"{method}: sequencer request failed ({type(exc).__name__})"
        ) from exc
    if not isinstance(result, dict) or result.get("id") != 1:
        raise DeploymentError(f"{method}: malformed JSON-RPC response")
    if "error" in result:
        raise DeploymentError(f"{method}: JSON-RPC error")
    channel = result.get("result")
    if not isinstance(channel, str) or not re.fullmatch(r"[0-9a-fA-F]{64}", channel):
        raise DeploymentError("getChannelId returned an invalid network identity")
    return channel.lower()


@contextmanager
def exclusive(path):
    with path.open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as exc:
            raise DeploymentError(f"Deployment already in progress: {path}") from exc
        yield


@contextmanager
def connected_wallet(env):
    home = Path(env["LEE_WALLET_HOME_DIR"]).resolve()
    config = json.loads((home / "wallet_config.json").read_text())
    storage = home / "storage.json"
    if not storage.is_file():
        raise DeploymentError(f"No wallet storage at {home}")
    connection = config["sequencer"]
    override = env.get("SEQUENCER_ADDR")
    if override and override.rstrip("/") != connection["sequencer_addr"].rstrip("/"):
        # Never forward saved credentials to a different endpoint.
        connection = {"sequencer_addr": override}
    config["sequencer"] = endpoint(connection)
    channel = channel_id(config["sequencer"])
    with exclusive(home / ".stablecoin-deploy.lock"), tempfile.TemporaryDirectory() as run:
        # A public send only reads the wallet. Account creation replaces storage.json
        # atomically, so the shell runs it in the real home, never over this symlink.
        run_home = Path(run)
        (run_home / "storage.json").symlink_to(storage)
        atomic_write(run_home / "wallet_config.json", json.dumps(config))
        env["LEE_WALLET_HOME_DIR"] = str(run_home)
        env["STABLECOIN_ACCOUNT_HOME"] = str(home)
        yield channel


def public_id(name, value, env):
    alphabet = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"
    if not re.fullmatch(f"[{alphabet}]{{32,44}}", value):
        value = subprocess.check_output(
            ["wallet", "account", "id", "--account-id", value], env=env, text=True
        ).strip()
    # Reject a truncated admin, authority or program id before locking any inputs.
    if re.fullmatch(f"[{alphabet}]{{32,44}}", value):
        number = 0
        for char in value:
            number = number * 58 + alphabet.index(char)
        zeros = len(value) - len(value.lstrip("1"))
        if zeros + (number.bit_length() + 7) // 8 == 32:
            return value
    raise DeploymentError(f"{name} must be a 32-byte base58 id or wallet label")


def prepare(env, progress):
    for name in ACCOUNTS | {prefix + "_PROGRAM_ID" for prefix in PROGRAMS}:
        if env.get(name):
            env[name] = public_id(name, env[name], env)
    for name, (minimum, maximum) in NUMBERS.items():
        if name in env:
            value = env[name]
            if not re.fullmatch("[0-9]+", value) or not minimum <= int(value) <= maximum:
                raise DeploymentError(f"{name} must be an integer in [{minimum}, {maximum}]")
            env[name] = str(int(value))
    saved = progress.get("inputs", {})
    for name in ACCOUNTS | NAMES | NUMBERS.keys():
        if name in saved:
            if env.get(name, saved[name]) != saved[name]:
                raise DeploymentError(f"{name} differs from this deployment")
            if saved[name]:
                env[name] = saved[name]
    for name in NAMES:
        if name in env and not 1 <= len(env[name].encode()) <= 64:
            raise DeploymentError(f"{name} must be 1 to 64 bytes")

    for name in ("STABLECOIN_ADMIN", "COLLATERAL_DEFINITION",
                 "STABLECOIN_MINIMUM_DEBT_AMOUNT", "STABLECOIN_DEBT_CEILING"):
        if not env.get(name):
            raise DeploymentError(f"{name} is required")
    if not env.get("STABLECOIN_ORACLE_SOURCE") and not env.get("MARKET_PRICE_ORACLE_ID"):
        raise DeploymentError("Set STABLECOIN_ORACLE_SOURCE or MARKET_PRICE_ORACLE_ID")
    if int(env["STABLECOIN_MINIMUM_DEBT_AMOUNT"]) > int(env["STABLECOIN_DEBT_CEILING"]):
        raise DeploymentError("STABLECOIN_MINIMUM_DEBT_AMOUNT exceeds STABLECOIN_DEBT_CEILING")
    env["STABLECOIN_INPUTS"] = json.dumps({
        name: env.get(name, "") for name in sorted(ACCOUNTS | NAMES | NUMBERS.keys())
    })
    build = []
    for prefix, guest in PROGRAMS.items():
        key = prefix + "_PROGRAM_ID"
        program = progress.get("programs", {}).get(prefix)
        env.pop(prefix + "_IMAGE_ID", None)
        env.pop(prefix + "_PENDING_HEADER", None)
        if program:
            if env.get(key, program["id"]) != program["id"]:
                raise DeploymentError(f"{key} differs from this deployment")
            env[key] = program["id"]
            env[prefix + "_IMAGE_ID"] = program["image"]
            if program.get("pending"):
                # The loader writes the header last. Reuse the same header if its
                # transaction was interrupted, or verify it if it did land.
                states = subprocess.check_output(
                    ["spel", "inspect", program["id"]], env=env, text=True
                )
                if not json.loads(states):
                    env[prefix + "_PENDING_HEADER"] = env.pop(key)
        binary = env.get(prefix + "_BIN")
        if not env.get(key) and not binary:
            build.append(guest)
            env[prefix + "_BIN"] = str(ROOT / "target/guest" / (guest + ".bin"))
        elif env.get(key) and binary:
            image = subprocess.check_output(
                ["spel", "program-id", binary, "--format", "hex"], cwd=ROOT, env=env, text=True
            ).strip()
            if not re.fullmatch("[0-9a-fA-F]{64}", image):
                raise DeploymentError(f"Invalid local {guest} ImageID")
            if program and image != program["image"]:
                raise DeploymentError(f"{guest} ImageID differs from this deployment")
            env[prefix + "_IMAGE_ID"] = image
    if not env.get("COLLATERAL_HOLDING") and not env.get("TOKEN_PROGRAM_ID"):
        raise DeploymentError("Existing collateral requires TOKEN_PROGRAM_ID")
    if env.get("MARKET_PRICE_ORACLE_ID") and not all(env.get(k + "_PROGRAM_ID") for k in PROGRAMS):
        raise DeploymentError("Existing oracle requires all three deployed program IDs")
    if build:
        subprocess.run(["make", "build-programs", "PROGRAMS=" + " ".join(build)],
                       cwd=ROOT, env=env, check=True)


def deploy(env, channel, directory):
    checkpoint = directory / ".progress.json"
    progress = json.loads(checkpoint.read_text()) if checkpoint.exists() else {}
    if progress and progress.get("channelId") != channel:
        raise DeploymentError("Deployment directory belongs to another sequencer channel")
    prepare(env, progress)
    env["STABLECOIN_CHECKPOINT"] = str(checkpoint)
    env["STABLECOIN_CHANNEL"] = channel
    with tempfile.TemporaryDirectory(dir=directory) as run:
        manifest = Path(run) / "deployment.json"
        env["STABLECOIN_MANIFEST_OUT"] = str(manifest)
        subprocess.run([ROOT / "scripts/deploy-stablecoin.sh"], cwd=ROOT, env=env, check=True)
        data = json.loads(manifest.read_text())
        progress = json.loads(checkpoint.read_text())
        data.update(channelId=channel, programs=progress["programs"])
        # Keep verified binaries outside the shared guest build directory. A
        # reused header with no local build must not advertise an unrelated file.
        for prefix, field in (("TOKEN", "tokenBin"), ("TWAP", "twapOracleBin"),
                              ("STABLECOIN", "stablecoinBin")):
            image = data["programs"][prefix]["image"]
            filename = f"{PROGRAMS[prefix]}-{image}.bin"
            snapshot = directory / filename
            binary = env.get(prefix + "_BIN")
            if binary:
                staged = Path(run) / filename
                shutil.copyfile(ROOT / binary, staged)
                subprocess.run(["spel", "program-info", data["programs"][prefix]["id"],
                                "--verify", staged, "--format", "json"],
                               env=env, check=True, stdout=subprocess.DEVNULL)
                staged.replace(snapshot)
            data[field] = str(snapshot) if snapshot.exists() else None
    exports = {
        "TOKEN_PROGRAM_ID": "tokenProgramId",
        "TWAP_PROGRAM_ID": "twapOracleProgramId",
        "STABLECOIN_PROGRAM_ID": "stablecoinProgramId",
        "STABLECOIN_ADMIN_ID": "admin",
        "FREEZE_AUTHORITY_ID": "freezeAuthority",
        "STABLECOIN_DEFINITION_ID": "stablecoinDefinition",
        "STABLECOIN_ENGINE_ID": "engine",
        "SURPLUS_HOLDING_ID": "surplusHolding",
        "COLLATERAL_DEFINITION": "collateralDefinition",
        "COLLATERAL_HOLDING": "collateralHolding",
        "ORACLE_PRICE_ACCOUNT_ID": "marketPriceOracle",
    }
    lines = [f"export {key}={shlex.quote(data[field])}" for key, field in exports.items()]
    atomic_write(directory / "deployment.env", "\n".join(lines) + "\n")
    atomic_write(directory / "deployment.json", json.dumps(data, indent=2) + "\n")
    print(f"Deployment verified. See {directory}/deployment.json and deployment.env")


def main():
    argparse.ArgumentParser(
        description=__doc__,
        epilog="Set STABLECOIN_ADMIN, STABLECOIN_ORACLE_SOURCE or MARKET_PRICE_ORACLE_ID, "
               "COLLATERAL_DEFINITION, STABLECOIN_MINIMUM_DEBT_AMOUNT and STABLECOIN_DEBT_CEILING. "
               "Use SEQUENCER_ADDR to override the wallet endpoint for this run and "
               "DEPLOYMENT_DIR to select a separate deployment. See docs/testnet-runbook.md.",
    ).parse_args()
    env = dict(os.environ, REPO_ROOT=str(ROOT))
    with connected_wallet(env) as channel:
        directory = Path(env.get("DEPLOYMENT_DIR", ROOT / "target/deployments/stablecoin" / channel))
        directory = directory.resolve()
        directory.mkdir(parents=True, exist_ok=True)
        with exclusive(directory / ".deployment.lock"):
            deploy(env, channel, directory)


if __name__ == "__main__":
    try:
        main()
    except (DeploymentError, OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(f"Error: {exc}")
