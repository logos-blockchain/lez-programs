"""Exercise the standalone journey and its API coverage without a running chain."""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

from stablecoin_fake_tool import address

with patch.object(sys, "path", [str(Path(__file__).resolve().parents[1]), *sys.path]):
    import test_stablecoin_devnet as devnet


class JourneyTests(unittest.TestCase):
    def setUp(self):
        state = tempfile.TemporaryDirectory()
        self.addCleanup(state.cleanup)
        self.runner = devnet.Journey(SimpleNamespace(state_dir=state.name, port=3140))
        self.runner.accounts = {
            role: address(role)
            for role in ("admin", "collateral_definition", "collateral_holding",
                         "market_price_oracle", "stablecoin_definition")
        }
        with patch.dict("os.environ", clear=True):
            self.runner.manifest = {"settings": devnet.deployment.settings({})}
        self.runner.cli = self.cli
        self.runner.rpc.call = lambda method, params=(): 1 if method == "getLastBlockId" else [{}, 1]
        self.stale = False
        self.debt = "0"
        self.collateral = "0"
        self.normalized = "100"
        self.recovers = True

    def cli(self, operation, module, method, *args):
        self.assertEqual(operation, "call")
        if module == "lez_core":
            values = {
                "create_account_public": address("new"),
                "register_public_account": json.dumps({"success": True, "tx_hash": "11" * 32}),
                "sync_to_block": 0, "save": 0,
            }
            return {"result": values[method]}
        item = json.loads(args[0].removeprefix("json:")) if args else {}
        result = {"status": "ok", "transactionId": "22" * 32}
        if method == "initializeProgram":
            result.update(status="error", error="already_initialized")
        elif method == "generateDebt":
            if item["amount"] == "1":
                result.update(status="error", error="protocol_frozen")
            else:
                self.debt, self.collateral = "100", "1500"
        elif method == "repayDebt":
            self.debt, self.collateral = "0", "0"
        elif method == "positionAccount":
            self.assertEqual(item, {"ownerId": self.runner.accounts["admin"], "positionNonce": "0"})
            result.update(position={**item, "collateralAmount": self.collateral,
                                    "normalizedDebtAmount": self.normalized})
        elif method == "positionHealth":
            result.update(collateralAmount=self.collateral, nominalDebt=self.debt, isCollateralized=True)
        elif method == "inspectHolding":
            result.update(holding={"balanceRaw": self.debt})
        elif method == "inspectDefinition":
            result.update(definition={"totalSupplyRaw": self.debt})
        elif method == "setTimingParameters":
            self.stale = item["newMaximumOraclePriceAgeMilliseconds"] == "1" or not self.recovers
        elif method == "redemptionRateUpdateQuote":
            result.update(canSubmit=not self.stale)
        elif method == "updateRedemptionRate" and self.stale:
            result.update(status="error", error="oracle_stale")
        elif method == "setAdmin":
            self.admin = item["newAdminId"]
        elif method == "setMinimumCollateralizationRatio" and item["adminId"] != self.admin:
            result.update(status="error", error="admin_mismatch")
        elif method == "setFreezeAuthority":
            self.authority = item["newFreezeAuthorityId"]
        elif method == "freeze" and item["freezeAuthorityId"] != self.authority:
            result.update(status="error", error="freeze_authority_mismatch")
        return {"result": result}

    def run_journey(self):
        self.admin = self.authority = self.runner.accounts["admin"]
        with contextlib.redirect_stdout(io.StringIO()):
            self.runner.journey()

    def test_missing_daemon_executable_does_not_strand_the_sequencer(self):
        sequencer = Mock(pid=123)
        sequencer.poll.return_value = None
        self.runner.processes.append(sequencer)
        self.runner.cli = Mock(side_effect=FileNotFoundError())
        with patch.object(devnet.os, "killpg") as kill:
            self.runner.stop()
        kill.assert_called_once_with(123, devnet.signal.SIGTERM)
        sequencer.wait.assert_called_once_with(timeout=15)

    def test_journey_covers_module_api_including_stored_position(self):
        self.run_journey()
        report = json.loads((self.runner.state / "report.json").read_text())
        self.assertIn("positionAccount", report["stablecoinMethods"])

    def test_inconsistent_stored_debt_fails_before_success_report(self):
        self.normalized = "99"
        with self.assertRaisesRegex(RuntimeError, "stored position"):
            self.run_journey()
        self.assertFalse((self.runner.state / "report.json").exists())

    def test_blocked_quote_after_restoring_limits_is_not_recovery(self):
        self.recovers = False
        with self.assertRaisesRegex(RuntimeError, "remains blocked"):
            self.run_journey()
