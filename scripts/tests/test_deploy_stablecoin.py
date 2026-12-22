"""Exercise the resumable runner, its CLI commands and its on-chain verification."""

import json
import os
import shlex
import shutil
import subprocess
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ADMIN, SOURCE, COLLATERAL, HOLDING, OTHER = (ch * 43 for ch in "ABCHX")
TOKEN = "5" * 43
CHANNEL = "01" * 32


class DeploymentTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix='test "deployment" ')
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.config = self.root / "wallet_config.json"
        self.storage = self.root / "storage.json"
        self.storage.write_text(json.dumps([ADMIN, SOURCE, COLLATERAL, HOLDING]))
        self.ledger = self.root / "ledger.json"
        self.ledger.write_text(json.dumps({"programs": {}, "actors": {}, "tx": []}))
        self.directory = self.root / "deployment"
        self.progress = self.directory / ".progress.json"
        self.manifest = self.directory / "deployment.json"
        self.channel = CHANNEL
        self.auth = []

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_args):
                pass

            def do_POST(handler):
                self.auth.append(handler.headers.get("Authorization"))
                body = json.loads(handler.rfile.read(int(handler.headers["Content-Length"])))
                if body["method"] != "getChannelId":
                    handler.send_error(400)
                    return
                handler.send_response(200)
                handler.end_headers()
                handler.wfile.write(json.dumps({"result": self.channel, "id": body["id"]}).encode())

        server = HTTPServer(("127.0.0.1", 0), Handler)
        self.addCleanup(server.server_close)
        thread = threading.Thread(target=server.serve_forever, args=(0.01,))
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        self.url = f"http://127.0.0.1:{server.server_port}"
        self.config.write_text(json.dumps({"sequencer": {"sequencer_addr": self.url}}))
        (self.root / "scripts").mkdir()
        (self.root / "artifacts").mkdir()
        for script in ("deploy-stablecoin.sh", "deploy_stablecoin.py", "workspace-env.sh"):
            shutil.copy2(ROOT / "scripts" / script, self.root / "scripts")
        self.env = {
            "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
            "HOME": str(self.root), "LEE_WALLET_HOME_DIR": str(self.root),
            "LEDGER": str(self.ledger), "DEPLOYMENT_DIR": str(self.directory),
            "REPO_ROOT": str(self.root),
        }
        for tool in ("wallet", "spel", "cargo"):
            executable = self.root / tool
            shutil.copyfile(Path(__file__).with_name("stablecoin_fake_tool.py"), executable)
            executable.chmod(0o755)
        for prefix, name, digit in (("TOKEN", "token", "a"), ("TWAP", "twap_oracle", "b"),
                                    ("STABLECOIN", "stablecoin", "c")):
            (self.root / f"artifacts/{name}-idl.json").write_text("{}")
            binary = self.root / f"{name}.bin"
            binary.write_text(digit * 64)
            self.env[prefix + "_BIN"] = str(binary)
        self.options = {
            "STABLECOIN_ADMIN": ADMIN, "STABLECOIN_ORACLE_SOURCE": SOURCE,
            "COLLATERAL_DEFINITION": COLLATERAL, "COLLATERAL_HOLDING": HOLDING,
            "STABLECOIN_MINIMUM_DEBT_AMOUNT": "10", "STABLECOIN_DEBT_CEILING": str(2**128 - 1),
        }

    def run_script(self, error=None, **options):
        result = subprocess.run(
            [ROOT / "apps/stablecoin/tests/testnet/setup-stablecoin-testnet.sh"],
            text=True, capture_output=True, timeout=30, cwd=self.root, env=self.env | options,
        )
        if error is None:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(error, result.stderr)
        return result

    def state(self):
        return json.loads(self.ledger.read_text())

    def test_fresh_deployment_then_read_only_resume(self):
        self.run_script(**self.options)
        initial = self.state()
        self.assertEqual(initial["tx"], ["deploy"] * 3 + [
            "new-definition", "create-current-tick-account", "create-price-accounts", "initialize",
        ])
        manifest = json.loads(self.manifest.read_text())
        self.assertEqual(manifest["channelId"], CHANNEL)
        self.assertEqual(manifest["debtCeiling"], str(2**128 - 1))
        self.assertEqual(manifest["programs"]["TOKEN"]["image"], "a" * 64)
        env = (self.directory / "deployment.env").read_text()
        self.assertIn(f"export TOKEN_PROGRAM_ID={TOKEN}", env)
        self.assertIn(f"export STABLECOIN_ADMIN_ID={ADMIN}", env)
        self.assertIn(manifest["stablecoinProgramId"], json.loads(self.storage.read_text()))
        self.storage.write_text("[]")
        params = initial["actors"][manifest["engine"] + "@" + manifest["stablecoinProgramId"]]
        params["Engine"]["parameters"]["admin_account_id"] = OTHER
        self.ledger.write_text(json.dumps(initial))
        self.run_script()
        env = (self.directory / "deployment.env").read_text()
        self.assertIn(f"export STABLECOIN_ADMIN_ID={OTHER}", env)
        sourced = dict(shlex.split(line)[1].split("=", 1) for line in env.splitlines())
        self.run_script(**sourced)
        self.assertEqual(self.state(), initial)

    def test_invalid_collateral_bindings_do_not_poison_checkpoint(self):
        state = self.state()
        state["programs"] = {HOLDING: "c" * 64, TOKEN: "a" * 64, SOURCE: "c" * 64}
        state["actors"][f"{HOLDING}@{TOKEN}"] = {"Holding": {"definition_id": OTHER}}
        state["actors"][f"{SOURCE}@{TOKEN}"] = {"Holding": {"definition_id": OTHER}}
        self.ledger.write_text(json.dumps(state))
        for message, options in (
            ("must differ", {"COLLATERAL_HOLDING": COLLATERAL}),
            ("holding must be empty", {"TOKEN_PROGRAM_ID": TOKEN}),
            ("header must not double", {"STABLECOIN_PROGRAM_ID": HOLDING}),
            ("initial holding must be empty", {"STABLECOIN_PROGRAM_ID": SOURCE, "TOKEN_PROGRAM_ID": TOKEN}),
            ("zero collateral mint authority", {"COLLATERAL_MINT_AUTHORITY": "1" * 32}),
            ("32-byte base58", {"STABLECOIN_ADMIN": "A" * 32}),
        ):
            with self.subTest(options=options):
                self.run_script(message, **(self.options | options))
                self.assertFalse(self.progress.exists())
                self.assertFalse(self.state()["tx"])

    def test_label_and_leading_zeros_resume_with_the_same_command(self):
        options = self.options | {"STABLECOIN_ADMIN": "0", "STABLECOIN_MINIMUM_DEBT_AMOUNT": "010"}
        self.run_script(**options)
        initial = self.state()
        self.run_script(**options)
        self.assertEqual(self.state(), initial)

    def test_wrong_channel_and_changed_input_leave_checkpoint_unchanged(self):
        self.run_script(**self.options)
        checkpoint = self.progress.read_bytes()
        self.run_script("differs", STABLECOIN_DEBT_CEILING="1000")
        self.channel = "02" * 32
        self.run_script("another sequencer channel")
        self.assertEqual(self.progress.read_bytes(), checkpoint)

    def test_signer_check_precedes_deployments(self):
        for key in ("STABLECOIN_ORACLE_SOURCE", "FEE_PAYER", "COLLATERAL_HOLDING", "COLLATERAL_DEFINITION"):
            with self.subTest(key=key):
                self.run_script("not a public account", **(self.options | {key: OTHER}))
                self.assertFalse(self.progress.exists())
                self.assertFalse(self.state()["tx"])

    def test_explicit_binary_mismatch_is_rejected_before_adoption(self):
        state = self.state()
        state["programs"][TOKEN] = "b" * 64
        self.ledger.write_text(json.dumps(state))
        self.run_script("ImageID differs", TOKEN_PROGRAM_ID=TOKEN, **self.options)
        self.assertFalse(self.progress.exists())
        self.assertFalse(self.state()["tx"])

    def test_unowned_header_blocks_other_transactions(self):
        state = self.state()
        state["programs"][OTHER] = "c" * 64
        self.ledger.write_text(json.dumps(state))
        self.run_script("STABLECOIN_PROGRAM_ID is not", STABLECOIN_PROGRAM_ID=OTHER, **self.options)
        self.assertFalse(self.state()["tx"])

    def test_interrupted_after_submission_does_not_duplicate_program_or_collateral(self):
        self.run_script("failed", INTERRUPT_AFTER="deploy", **self.options)
        self.assertFalse(self.manifest.exists())
        self.run_script("failed", INTERRUPT_AFTER="new-definition")
        self.run_script()
        self.assertEqual(self.state()["tx"].count("deploy"), 3)
        self.assertEqual(self.state()["tx"].count("new-definition"), 1)
        binary = Path(json.loads(self.manifest.read_text())["tokenBin"])
        Path(self.env["TOKEN_BIN"]).write_text("e" * 64)
        self.assertEqual(binary.read_text(), "a" * 64)

    def test_unconfirmed_header_retains_key_and_checks_image_on_retry(self):
        self.run_script("failed", REFUSE_DEPLOY="yes", **self.options)
        Path(self.env["TOKEN_BIN"]).write_text("e" * 64)
        self.run_script("ImageID changed")
        Path(self.env["TOKEN_BIN"]).write_text("a" * 64)
        self.run_script()
        self.assertIn(TOKEN, self.state()["programs"])

    def test_endpoint_override_keeps_wallet_config_and_does_not_forward_credentials(self):
        saved = json.dumps({"sequencer": {
            "sequencer_addr": "http://elsewhere.invalid",
            "basic_auth": {"username": "example", "password": "secret"},
        }})
        self.config.write_text(saved)
        self.run_script(SEQUENCER_ADDR=self.url, **self.options)
        self.assertEqual(self.auth, [None])
        self.assertEqual(self.config.read_text(), saved)

    def test_read_failure_does_not_trigger_transactions(self):
        self.run_script(**self.options)
        state = self.state()
        self.run_script("Error", FAIL_INSPECT=f"{COLLATERAL}@{TOKEN}")
        self.assertEqual(self.state(), state)

    def test_external_collateral_and_oracle_validated_before_binding(self):
        self.run_script(**self.options)
        state = self.state()
        manifest = json.loads(self.manifest.read_text())
        self.directory = self.root / "adopt"
        self.env["DEPLOYMENT_DIR"] = str(self.directory)
        overrides = dict(self.options)
        del overrides["COLLATERAL_HOLDING"], overrides["STABLECOIN_ORACLE_SOURCE"]
        overrides.update(TOKEN_PROGRAM_ID=TOKEN, TWAP_PROGRAM_ID=manifest["twapOracleProgramId"],
                         STABLECOIN_PROGRAM_ID=manifest["stablecoinProgramId"],
                         MARKET_PRICE_ORACLE_ID=manifest["marketPriceOracle"])
        self.run_script("no token definition", **(overrides | {"COLLATERAL_DEFINITION": OTHER}))
        self.run_script("no price", **(overrides | {"MARKET_PRICE_ORACLE_ID": OTHER}))
        self.assertFalse((self.directory / ".progress.json").exists())
        self.run_script(**overrides)
        self.assertEqual(self.state(), state)
