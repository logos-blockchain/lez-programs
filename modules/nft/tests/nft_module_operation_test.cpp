#include "test_support.h"

#include <string>

using namespace nft_test;

namespace {

// A transfer of HOLDING (a copy of DEFINITION) to RECIPIENT, an empty holding of it.
struct TransferFixture : Fixture {
    TransferFixture() {
        nft(HOLDING, status(HOLDING, "copy"));
        nft(RECIPIENT, status(RECIPIENT, "copy", DEFINITION, true));
        ffi::success("nft_transfer_plan", plan({HOLDING, RECIPIENT}, {true, false}));
    }
    json send(const std::string& payer = PAYER) {
        return module.transfer(HOLDING, RECIPIENT, payer);
    }
};

}  // namespace

LOGOS_TEST(create_needs_fresh_wallet_accounts) {
    Fixture f;
    ffi::success("nft_create_plan", plan({DEFINITION, MASTER}, {true, true}));
    const auto create = [&] {
        return f.module.createNft(DEFINITION, MASTER, "Art", "3", "Simple", "", "", PAYER);
    };
    assertError(create(), "account_not_owned");

    f.own(DEFINITION);
    f.own(MASTER);
    f.nft(MASTER, status(MASTER, "master"));
    assertError(create(), "account_not_empty");
    LOGOS_ASSERT_EQ(ffi::calls("nft_create_plan"), 0);

    f.lez().accounts.erase(MASTER);
    const json result = create();
    assertOk(result);
    LOGOS_ASSERT_EQ(result.at("transactionId"), json(TX));
    const json request = ffi::lastRequest("nft_create_plan");
    LOGOS_ASSERT_EQ(request.at("nftProgramId"), json(PROGRAM));
    LOGOS_ASSERT_EQ(request.at("definitionTargetId"), json(DEFINITION));
    LOGOS_ASSERT_EQ(request.at("printableSupplyRaw"), json("3"));
}

LOGOS_TEST(create_fails_when_the_wallet_cannot_list_or_read) {
    Fixture f;
    f.lez().inventory_fails = true;
    assertError(f.module.createNft(DEFINITION, MASTER, "Art", "3", "Simple", "", "", PAYER),
                "backend_error");
    f.lez().inventory_fails = false;
    f.lez().failing_reads.insert(DEFINITION);
    assertError(f.module.createNft(DEFINITION, MASTER, "Art", "3", "Simple", "", "", PAYER),
                "backend_error");
}

LOGOS_TEST(create_passes_the_planners_validation_errors) {
    Fixture f;
    f.own(DEFINITION);
    f.own(MASTER);
    ffi::failure("nft_create_plan", "invalid_name");
    assertError(f.module.createNft(DEFINITION, MASTER, "", "3", "Simple", "", "", PAYER),
                "invalid_name");
    LOGOS_ASSERT_TRUE(f.lez().submissions.empty());
}

LOGOS_TEST(initialize_needs_a_fresh_wallet_holding) {
    Fixture f;
    ffi::success("nft_initialize_holding_plan", plan({HOLDING, DEFINITION}, {true, false}));
    assertError(f.module.initializeHolding(DEFINITION, HOLDING, PAYER), "account_not_owned");
    f.own(HOLDING);
    assertOk(f.module.initializeHolding(DEFINITION, HOLDING, PAYER));
    LOGOS_ASSERT_EQ(ffi::lastRequest("nft_initialize_holding_plan").at("holdingTargetId"),
                    json(HOLDING));
}

// The same account twice is refused before any account is read.
LOGOS_TEST(every_operation_refuses_duplicate_ids_before_reading) {
    Fixture f;
    f.own(DEFINITION);
    f.nft(HOLDING, status(HOLDING, "copy"));
    assertError(f.module.createNft(DEFINITION, DEFINITION, "Art", "3", "Simple", "", "", PAYER),
                "duplicate_account_id");
    assertError(f.module.initializeHolding(DEFINITION, DEFINITION, PAYER),
                "duplicate_account_id");
    assertError(f.module.transfer(HOLDING, HOLDING, PAYER), "duplicate_account_id");
    assertError(f.module.printNft(HOLDING, HOLDING, PAYER), "duplicate_account_id");
    assertError(f.module.burn(HOLDING, HOLDING, "1", PAYER), "duplicate_account_id");
    // Neither hex case nor base58 hides a duplicate.
    f.lez().base58["holding-b58"] = HOLDING;
    assertError(f.module.transfer("holding-b58", HOLDING, PAYER), "duplicate_account_id");
    const std::string upper(64, 'A');
    const std::string lower(64, 'a');
    assertError(f.module.transfer(upper, lower, PAYER), "duplicate_account_id");
    LOGOS_ASSERT_TRUE(f.lez().reads.empty());
}

LOGOS_TEST(operations_reject_invalid_ids) {
    Fixture f;
    assertError(f.module.transfer("nope", RECIPIENT, PAYER), "invalid_account_id");
    assertError(f.module.printNft(MASTER, "", PAYER), "invalid_account_id");
    assertError(f.module.burn(std::string(64, '0'), HOLDING, "1", PAYER), "invalid_account_id");
    assertError(f.module.initializeHolding(DEFINITION, "zz", PAYER), "invalid_account_id");
}

LOGOS_TEST(transfer_checks_the_sender_and_recipient) {
    TransferFixture f;
    assertOk(f.send());

    f.nft(HOLDING, status(HOLDING, "copy", DEFINITION, true));
    assertError(f.send(), "nothing_to_transfer");
    f.nft(HOLDING, status(HOLDING, "definition"));
    assertError(f.send(), "invalid_holding_data");
    f.lez().accounts.erase(HOLDING);
    assertError(f.send(), "invalid_holding_data");
    f.nft(HOLDING, status(HOLDING, "copy"));

    f.lez().accounts.erase(RECIPIENT);
    assertError(f.send(), "recipient_not_initialized");
    f.nft(RECIPIENT, status(RECIPIENT, "copy", OTHER_DEFINITION, true));
    assertError(f.send(), "recipient_definition_mismatch");
    f.nft(RECIPIENT, status(RECIPIENT, "copy", DEFINITION, false));
    assertError(f.send(), "recipient_not_empty");
    LOGOS_ASSERT_EQ(f.lez().submissions.size(), static_cast<std::size_t>(1));
}

LOGOS_TEST(print_needs_a_master_with_printable_supply) {
    Fixture f;
    nft_test::json master = status(MASTER, "master");
    master["printBalanceRaw"] = "2";
    f.nft(MASTER, master);
    f.nft(RECIPIENT, status(RECIPIENT, "copy", DEFINITION, true));
    ffi::success("nft_print_plan", plan({MASTER, RECIPIENT}, {true, false}));
    assertOk(f.module.printNft(MASTER, RECIPIENT, PAYER));

    master["printBalanceRaw"] = "1";  // the master's own unit isn't printable
    f.nft(MASTER, master);
    assertError(f.module.printNft(MASTER, RECIPIENT, PAYER), "print_supply_exhausted");
    f.nft(MASTER, status(MASTER, "copy"));
    assertError(f.module.printNft(MASTER, RECIPIENT, PAYER), "not_a_master");
}

LOGOS_TEST(burn_checks_the_holding_before_planning) {
    Fixture f;
    ffi::success("nft_burn_plan", plan({HOLDING, DEFINITION}, {true, false}));
    const auto burn = [&] { return f.module.burn(DEFINITION, HOLDING, "1", PAYER); };

    assertError(burn(), "invalid_holding_data");  // unknown to the sequencer
    f.nft(HOLDING, status(HOLDING, "definition"));
    assertError(burn(), "invalid_holding_data");
    f.nft(HOLDING, status(HOLDING, "copy", OTHER_DEFINITION));
    assertError(burn(), "holding_definition_mismatch");
    f.nft(HOLDING, status(HOLDING, "copy", DEFINITION, true));
    assertError(burn(), "nothing_to_burn");
    LOGOS_ASSERT_EQ(ffi::calls("nft_burn_plan"), 0);

    f.nft(HOLDING, status(HOLDING, "master"));
    assertOk(burn());
    LOGOS_ASSERT_EQ(ffi::lastRequest("nft_burn_plan").at("amountRaw"), json("1"));
}

LOGOS_TEST(submission_sends_the_plan_with_the_payer) {
    TransferFixture f;
    f.lez().base58["payer-b58"] = PAYER;
    const json result = f.send("payer-b58");
    assertOk(result);
    LOGOS_ASSERT_EQ(result.at("transactionId"), json(TX));
    const auto& sent = f.lez().submissions.at(0);
    LOGOS_ASSERT_EQ(json(sent.accounts), json({HOLDING, RECIPIENT}));
    LOGOS_ASSERT_EQ(json(sent.signers), json({true, false}));
    LOGOS_ASSERT_EQ(json(sent.programs), json({PROGRAM, PROGRAM}));
    LOGOS_ASSERT_EQ(json(sent.message), json({3, 1, 2}));
    LOGOS_ASSERT_EQ(sent.root, static_cast<std::uint64_t>(0));
    LOGOS_ASSERT_EQ(sent.payer, PAYER);
}

LOGOS_TEST(submission_needs_a_valid_fee_payer) {
    TransferFixture f;
    assertError(f.send(""), "invalid_fee_payer");
    assertError(f.send("unknown-b58"), "invalid_fee_payer");
    // A mention that doesn't sign can't pay.
    assertError(f.send(RECIPIENT), "invalid_fee_payer");
    // A signer can.
    assertOk(f.send(HOLDING));
    LOGOS_ASSERT_EQ(f.lez().submissions.size(), static_cast<std::size_t>(1));
}

LOGOS_TEST(submission_refuses_a_plan_for_another_program) {
    TransferFixture f;
    json other = plan({HOLDING, RECIPIENT}, {true, false});
    other["programId"] = std::string(64, '9');
    ffi::success("nft_transfer_plan", other);
    assertError(f.send(), "backend_error");
    LOGOS_ASSERT_TRUE(f.lez().submissions.empty());
}

LOGOS_TEST(submission_reports_wallet_refusals_with_the_reason) {
    TransferFixture f;
    f.lez().submission_reply = R"({"success":false,"error":"wallet FFI error 26"})";
    const json result = f.send();
    assertError(result, "transaction_refused");
    LOGOS_ASSERT_EQ(result.at("reason"), json("wallet FFI error 26"));
}

// Only an explicit `success: false` is a refusal; anything else malformed is a failed
// submission.
LOGOS_TEST(submission_reports_transport_failures_and_malformed_replies) {
    TransferFixture f;
    f.lez().submission_fails = true;
    assertError(f.send(), "wallet_submission_failed");
    f.lez().submission_fails = false;
    for (const char* reply : {"", "not json", "[]", R"({"tx_hash":"h"})",
                              R"({"success":"true","tx_hash":"h"})", R"({"success":true})",
                              R"({"success":true,"tx_hash":""})"}) {
        f.lez().submission_reply = reply;
        assertError(f.send(), "wallet_submission_failed");
    }
}
