#!/usr/bin/env python3
"""Small LEZ v0.4.1 CLI double. Every transaction modifies the fixture's actor map."""

import json
import os
import sys
from pathlib import Path

tool = Path(sys.argv[0]).name
args = sys.argv[1:]
home = Path(os.environ["LEE_WALLET_HOME_DIR"])
storage = home / "storage.json"
wallet = json.loads(storage.read_text())
ledger = Path(os.environ["LEDGER"])
chain = json.loads(ledger.read_text())
programs = chain["programs"]
actors = chain["actors"]
definition = "S" * 43
engine = "E" * 43
surplus = "U" * 43
price = "P" * 43


def arg(name):
    return args[args.index(name) + 1]


def commit(step):
    chain["tx"].append(step)
    ledger.write_text(json.dumps(chain))
    if os.environ.get("INTERRUPT_AFTER") == step:
        sys.exit(1)


def image(path):
    return Path(path).read_text()


if tool == "wallet" and args == ["account", "list"]:
    for address in wallet:
        print(f"m/1 Public/{address} [label]")
    print(f"Private/{'X' * 43}")
elif tool == "wallet" and args[:2] == ["account", "id"]:
    print(wallet[int(arg("--account-id"))])
elif tool == "wallet" and args == ["account", "new", "public"]:
    address = "123456789abcdefghijkmnopqrstuvwxyz"[len(wallet)] * 43
    wallet.append(address)
    temporary = home / ".storage"
    temporary.write_text(json.dumps(wallet))
    temporary.replace(storage)
    print(f"Generated new account with account_id Public/{address} at path m/1")
elif tool == "wallet" and args[:2] == ["program-loader", "deploy"]:
    assert arg("--payer").removeprefix("Public/") in wallet
    header = arg("--header").removeprefix("Public/")
    assert header in wallet and header not in programs
    if "--dry-run" not in args:
        if os.environ.get("REFUSE_DEPLOY"):
            sys.exit(1)
        programs[header] = image(arg("--elf"))
        commit("deploy")
elif tool == "cargo" and arg("--example") == "stablecoin_pdas":
    print(f"engine {engine}\nstablecoin_definition {definition}\nsurplus_holding {surplus}")
elif tool == "cargo" and arg("--example") == "twap_oracle_pdas":
    print(f"current_tick_account {args[-3]}\nprice_observations {'V' * 43}\noracle_price_account {price}")
elif tool == "spel" and args[0] == "program-id":
    assert arg("--format") == "hex"
    print(image(args[1]))
elif tool == "spel" and args[0] == "program-info":
    assert arg("--format") == "json"
    if "--verify" in args:
        assert image(arg("--verify")) == programs[args[1]]
    print(json.dumps({"address": args[1], "image_id": programs[args[1]]}))
elif tool == "spel" and args[0] == "inspect":
    print(json.dumps({"clock": "state"} if args[1].startswith("4Bdc") else
                     {"loader": "state"} if args[1] in programs else {}))
elif tool == "spel" and "inspect" in args:
    actor = arg("inspect")
    if os.environ.get("FAIL_INSPECT") == actor:
        sys.exit(1)
    print(json.dumps(actors.get(actor)))
elif tool == "spel" and "send" in args:
    program = arg("--program")
    root = arg("--root")
    step = arg("--")
    assert root in wallet and root == arg("--signer") and arg("--fee-payer") in wallet
    assert program in programs
    if step == "new-definition":
        assert arg("--holding") in wallet
        actors[f"{root}@{program}"] = {"Definition": {"authority": arg("--mint-authority")}}
        actors[f"{arg('--holding')}@{program}"] = {"Holding": {"definition_id": root}}
    elif step == "create-current-tick-account":
        actors[f"{root}@{program}"] = {"CurrentTick": {"source": {"Key": root}}}
    elif step == "create-price-accounts":
        actors[f"{price}@{program}"] = {"Price": {
            "base_asset": arg("--base-asset"), "quote_asset": arg("--quote-asset"),
            "price": str(2**64), "source_id": root,
        }}
    elif step == "initialize":
        assert root == program
        token = arg("--token-program-id")
        params = {key.replace("-", "_"): arg("--" + key) for key in (
            "collateral-definition-id", "market-price-oracle-id", "market-price-oracle-program-id",
            "token-program-id", "freeze-authority-account-id", "minimum-debt-amount", "debt-ceiling",
        )}
        params.update(stablecoin_definition_id=definition, admin_account_id=arg("--initial-admin-account-id"))
        actors[f"{engine}@{program}"] = {"Engine": {"parameters": params}}
        actors[f"{definition}@{token}"] = {"Definition": {"authority": definition}}
        actors[f"{surplus}@{token}"] = {"Holding": {"definition_id": definition}}
    else:
        sys.exit(f"unexpected step {step}")
    commit(step)
else:
    sys.exit(f"unexpected command: {tool} {args}")
