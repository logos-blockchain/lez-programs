"""Exercise the AMM setup with local CLI doubles and an isolated wallet."""

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROGRAMS = ("token", "amm", "twap_oracle", "token_mint_authority", "nft", "stablecoin")
LABELS = [
    "token-a-def", "token-a-holding", "token-b-def", "token-b-holding", "lp-holding",
    "token-c-def", "token-c-holding", "token-d-def", "token-d-holding", "holder2",
    "holder2-a-holding", "amm-owner",
]
for program in ("token", "amm", "twap", "mint-authority", "stablecoin", "nft"):
    if program == "nft":
        LABELS.extend(("collateral-def", "collateral-holding", "stablecoin-admin", "stablecoin-oracle-source"))
    LABELS.append(f"{program}-header")
    LABELS.extend(f"{program}-seg-{i}" for i in range(1, 11))
ADDRESSES = {label: f"{i:032x}".replace("0", "z") for i, label in enumerate(LABELS)}

FAKE_CLI = r'''#!/usr/bin/env bash
set -eu
case "${0##*/}" in
  wallet)
    case "$1 $2" in
      "account id")
        echo "$4" >> labels
        awk -v label="$4" '$1 == label {print $2}' accounts ;;
      "account get") echo 'Balance 1000000000000, nonce 0' ;;
      "program-loader deploy")
        if [ "$3" != --dry-run ]; then
          echo "$4" >> deployments
          echo 'Transaction is included in block 1'
        fi ;;
      *) exit 1 ;;
    esac ;;
  spel)
    case "$*" in
      "inspect "*) echo '{"clock":{}}' ;;
      *" inspect "*) echo '{"Pool":{"reserve_a":10000,"reserve_b":10000}}' ;;
      *" send "*) ;;
      *) exit 1 ;;
    esac ;;
  cargo)
    case "$*" in
      *" --example amm_pdas "*)
        for field in config pool vault_a vault_b pool_definition_lp lp_lock_holding current_tick_account protocol_fee_a protocol_fee_b; do
          echo "$field $field"
        done ;;
      *" --example mint_authority "*|*" --example faucet_allowance "*)
        echo 'base58: ffffffffffffffffffffffffffffffff' ;;
      *) exit 1 ;;
    esac ;;
  deploy-stablecoin.sh)
    jq -n 'env' > bootstrap.json
    exit "${BOOTSTRAP_EXIT:-0}" ;;
esac
'''


class AmmStablecoinSetupTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='amm "test" ')
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.setup = self.root / "apps/amm/tests/testnet"
        self.setup.mkdir(parents=True)
        self.home = self.setup / ".wallet"
        self.home.mkdir()
        (self.home / "storage.json").touch()
        (self.root / "accounts").write_text("".join(f"{k} {v}\n" for k, v in ADDRESSES.items()))
        (self.root / "scripts").mkdir()
        shutil.copy2(ROOT / "scripts/workspace-env.sh", self.root / "scripts")
        self.tools = self.root / "bin"
        self.tools.mkdir()
        self.bootstrap = self.root / "scripts/deploy-stablecoin.sh"
        for tool in (self.tools / "wallet", self.tools / "spel", self.tools / "cargo", self.bootstrap):
            tool.write_text(FAKE_CLI)
            tool.chmod(0o755)
        (self.root / "artifacts").mkdir()
        (self.root / "target/guest").mkdir(parents=True)
        for name in PROGRAMS:
            (self.root / f"artifacts/{name}-idl.json").write_text("{}")
            (self.root / f"target/guest/{name}.bin").write_bytes(b"guest fixture")

    def run_setup(self, success=True, **overrides):
        result = subprocess.run(
            ["bash", str(ROOT / "apps/amm/tests/testnet/setup-amm-testnet.sh")],
            env={
                "PATH": str(self.tools) + os.pathsep + os.environ["PATH"],
                "HOME": str(self.root), "REPO_ROOT": str(self.root),
                "TEST_WALLET_HOME": str(self.home),
                "TEST_SEQUENCER_ADDR": "http://isolated.invalid:3040",
                "TEST_DEPLOY_PAYER": "payer",
                **overrides,
            },
            cwd=self.root, capture_output=True, text=True, timeout=30,
        )
        self.assertEqual(result.returncode == 0, success, result.stdout + result.stderr)
        return result

    def assert_deployments(self, programs):
        labels = (self.root / "labels").read_text().splitlines()
        self.assertEqual(labels[:len(LABELS)], LABELS)
        self.assertEqual(
            (self.root / "deployments").read_text().splitlines(),
            [f"target/guest/{name}.bin" for name in programs],
        )

    def test_default_bootstrap_reuses_program_headers_wallet_and_faucet(self):
        self.run_setup(
            MARKET_PRICE_ORACLE_ID="other", DEPLOYMENT_DIR="other", STABLECOIN_CHECKPOINT="other",
            STABLECOIN_MINIMUM_DEBT_AMOUNT="42", STABLECOIN_DEBT_CEILING="99",
        )
        self.assert_deployments(PROGRAMS)
        env = json.loads((self.root / "bootstrap.json").read_text())
        config = json.loads((self.home / "wallet_config.json").read_text())
        self.assertEqual(config["sequencer"]["sequencer_addr"], "http://isolated.invalid:3040")
        self.assertEqual(env["LEE_WALLET_HOME_DIR"], str(self.home))
        self.assertEqual(env["FEE_PAYER"], "payer")
        self.assertEqual(env["STABLECOIN_MINIMUM_DEBT_AMOUNT"], "42")
        self.assertEqual(env["STABLECOIN_DEBT_CEILING"], "99")
        for variable, label in (
            ("TOKEN_PROGRAM_ID", "token-header"), ("TWAP_PROGRAM_ID", "twap-header"),
            ("STABLECOIN_PROGRAM_ID", "stablecoin-header"), ("STABLECOIN_ADMIN", "stablecoin-admin"),
            ("STABLECOIN_ORACLE_SOURCE", "stablecoin-oracle-source"),
            ("COLLATERAL_DEFINITION", "collateral-def"), ("COLLATERAL_HOLDING", "collateral-holding"),
        ):
            self.assertEqual(env[variable], ADDRESSES[label])
        faucet = json.loads((self.setup / "faucet.json").read_text())
        self.assertEqual(env["COLLATERAL_MINT_AUTHORITY"], faucet["mintAuthority"])
        self.assertEqual(faucet["faucetProgramId"], ADDRESSES["mint-authority-header"])
        for name in ("MARKET_PRICE_ORACLE_ID", "DEPLOYMENT_DIR", "STABLECOIN_CHECKPOINT"):
            self.assertNotIn(name, env)

    def test_opt_out_preserves_nft_account_indices_without_stablecoin_dependencies(self):
        self.bootstrap.unlink()
        (self.root / "target/guest/stablecoin.bin").unlink()
        (self.root / "artifacts/stablecoin-idl.json").unlink()
        self.run_setup(DEPLOY_STABLECOIN="0")
        self.assert_deployments(PROGRAMS[:-1])

    def test_failed_bootstrap_fails_setup(self):
        result = self.run_setup(success=False, DEPLOY_STABLECOIN="1", BOOTSTRAP_EXIT="1")
        self.assertIn("stablecoin deployment failed", result.stderr)
        self.assertNotIn("Setup complete.", result.stderr)

    def test_invalid_flag_stops_before_wallet_setup(self):
        result = self.run_setup(success=False, DEPLOY_STABLECOIN="false")
        self.assertIn("DEPLOY_STABLECOIN must be 0 or 1", result.stderr)
        self.assertFalse((self.home / "wallet_config.json").exists())
