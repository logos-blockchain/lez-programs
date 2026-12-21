#include "test_support.h"

#include <string>

using namespace oracle_test;

namespace {

json createRequest(const std::string& payer = PAYER) {
    return {{"priceSourceId", SOURCE},
            {"initialPrice", "18446744073709551616"},
            {"feePayerId", payer}};
}

json keeperRequest(const std::string& payer = PAYER) {
    return {{"priceSourceId", SOURCE}, {"windowDurationMs", WINDOW}, {"feePayerId", payer}};
}

}  // namespace

LOGOS_TEST(a_key_creates_its_current_tick) {
    Fixture f;
    ffi::success("oracle_feed_addresses", addresses(false));
    ffi::success("oracle_create_current_tick_account_plan", plan(true));
    assertError(f.module.createCurrentTickAccount(createRequest()), "source_not_signable");
    LOGOS_ASSERT_EQ(ffi::calls("oracle_create_current_tick_account_plan"), 0);

    f.own(SOURCE);
    const json result = f.module.createCurrentTickAccount(createRequest());
    assertOk(result);
    LOGOS_ASSERT_EQ(result.at("transactionId"), json(TX));
    LOGOS_ASSERT_EQ(result.at("currentTickAccountIdHex"), json(SOURCE));

    const json request = ffi::lastRequest("oracle_create_current_tick_account_plan");
    LOGOS_ASSERT_EQ(request.at("oracleProgramId"), json(PROGRAM));
    LOGOS_ASSERT_EQ(request.at("priceSourceId"), json(SOURCE));
    LOGOS_ASSERT_EQ(request.at("initialPrice"), json("18446744073709551616"));
    LOGOS_ASSERT_EQ(request.at("currentTick").at("id"), json(SOURCE));
    LOGOS_ASSERT_EQ(request.at("currentTick").at("status"), json("not_found"));

    LOGOS_ASSERT_EQ(f.lez().submissions.size(), std::size_t{1});
    const auto& sent = f.lez().submissions.front();
    LOGOS_ASSERT_EQ(json(sent.accounts), json({SOURCE, CLOCK_ACCOUNT}));
    LOGOS_ASSERT_EQ(json(sent.programs), json({PROGRAM, CLOCK_PROGRAM}));
    LOGOS_ASSERT_EQ(json(sent.signers), json({true, false}));
    LOGOS_ASSERT_EQ(sent.root, std::uint64_t{0});
    LOGOS_ASSERT_EQ(sent.payer, PAYER);
    LOGOS_ASSERT_EQ(json(sent.message), json({3, 1, 2}));
}

LOGOS_TEST(a_private_or_unlisted_source_cannot_sign) {
    Fixture f;
    f.lez().inventory.push_back(walletAccount(SOURCE, false));
    assertError(f.module.updateCurrentTick(
                    {{"priceSourceId", SOURCE}, {"price", "1"}, {"feePayerId", PAYER}}),
                "source_not_signable");
    f.lez().inventory_fails = true;
    assertError(f.module.updateCurrentTick(
                    {{"priceSourceId", SOURCE}, {"price", "1"}, {"feePayerId", PAYER}}),
                "backend_error");
}

LOGOS_TEST(opening_a_window_reads_the_whole_feed_and_normalizes_the_assets) {
    Fixture f;
    f.own(SOURCE);
    f.lez().base58["base"] = BASE;
    ffi::success("oracle_create_price_accounts_plan", plan(true));
    const json result = f.module.createPriceAccounts({{"priceSourceId", SOURCE},
                                                      {"windowDurationMs", WINDOW},
                                                      {"baseAssetId", "base"},
                                                      {"quoteAssetId", QUOTE},
                                                      {"feePayerId", PAYER}});
    assertOk(result);
    const json request = ffi::lastRequest("oracle_create_price_accounts_plan");
    LOGOS_ASSERT_EQ(request.at("baseAssetId"), json(BASE));
    LOGOS_ASSERT_EQ(request.at("quoteAssetId"), json(QUOTE));
    LOGOS_ASSERT_EQ(request.at("windowDurationMs"), json(WINDOW));
    LOGOS_ASSERT_EQ(request.at("observations").at("id"), json(OBSERVATIONS));
    LOGOS_ASSERT_EQ(request.at("price").at("id"), json(PRICE));

    assertError(f.module.createPriceAccounts({{"priceSourceId", SOURCE},
                                              {"windowDurationMs", WINDOW},
                                              {"baseAssetId", "unknown"},
                                              {"quoteAssetId", QUOTE},
                                              {"feePayerId", PAYER}}),
                "invalid_account_id");
}

// A wallet signs only for its keys: a program source's feed is opened by its program.
LOGOS_TEST(source_messages_are_for_key_feeds_only) {
    Fixture f;
    f.own(SOURCE);
    json request = createRequest();
    request["priceSourceProgramId"] = AMM;
    assertError(f.module.createCurrentTickAccount(request), "bad_request");
    LOGOS_ASSERT_EQ(ffi::calls("oracle_feed_addresses"), 0);
}

LOGOS_TEST(each_operation_takes_a_window_exactly_when_it_needs_one) {
    Fixture f;
    f.own(SOURCE);
    json request = createRequest();
    request["windowDurationMs"] = WINDOW;
    assertError(f.module.createCurrentTickAccount(request), "bad_request");
    request = keeperRequest();
    request.erase("windowDurationMs");
    assertError(f.module.recordTick(request), "bad_request");
    assertError(f.module.publishPrice(request), "bad_request");
}

LOGOS_TEST(requests_need_every_field_as_a_string) {
    Fixture f;
    f.own(SOURCE);
    json request = createRequest();
    request.erase("feePayerId");
    assertError(f.module.createCurrentTickAccount(request), "bad_request");
    request = createRequest();
    request["initialPrice"] = 1;
    assertError(f.module.createCurrentTickAccount(request), "bad_request");
    assertError(f.module.recordTick(json::array()), "bad_request");
    LOGOS_ASSERT_TRUE(f.lez().submissions.empty());
}

LOGOS_TEST(anyone_records_for_a_program_source_without_the_wallet_holding_it) {
    Fixture f;
    // The wallet can't even list its accounts: record needs no signature from it.
    f.lez().inventory_fails = true;
    ffi::success("oracle_record_tick_plan", plan(false));
    json request = keeperRequest();
    request["priceSourceProgramId"] = AMM;
    const json result = f.module.recordTick(request);
    assertOk(result);
    const json planned = ffi::lastRequest("oracle_record_tick_plan");
    LOGOS_ASSERT_EQ(planned.at("priceSourceProgramId"), json(AMM));
    LOGOS_ASSERT_EQ(planned.at("observations").at("id"), json(OBSERVATIONS));
    // Record doesn't check the price account.
    LOGOS_ASSERT_FALSE(planned.contains("price"));
    LOGOS_ASSERT_EQ(json(f.lez().submissions.front().signers), json({false, false}));
}

LOGOS_TEST(publishing_reads_the_price_account_too) {
    Fixture f;
    ffi::success("oracle_publish_price_plan", plan(false));
    assertOk(f.module.publishPrice(keeperRequest()));
    const json planned = ffi::lastRequest("oracle_publish_price_plan");
    LOGOS_ASSERT_EQ(planned.at("price").at("id"), json(PRICE));
}

LOGOS_TEST(the_planners_refusals_are_passed_on_and_nothing_is_sent) {
    Fixture f;
    for (const char* code : {"account_not_initialized", "already_initialized",
                             "invalid_account_data", "price_source_mismatch",
                             "account_read_failed", "invalid_window", "invalid_numeric_value"}) {
        ffi::failure("oracle_record_tick_plan", code);
        assertError(f.module.recordTick(keeperRequest()), code);
    }
    ffi::failure("oracle_record_tick_plan", "internal_detail");
    assertError(f.module.recordTick(keeperRequest()), "backend_error");
    LOGOS_ASSERT_TRUE(f.lez().submissions.empty());
}

LOGOS_TEST(any_wallet_account_pays_the_source_included) {
    Fixture f;
    ffi::success("oracle_record_tick_plan", plan(false));
    assertError(f.module.recordTick(keeperRequest("")), "invalid_fee_payer");
    // The record's root doesn't sign; the key source co-signs for the fee alone.
    assertOk(f.module.recordTick(keeperRequest(SOURCE)));
    const auto& record = f.lez().submissions.back();
    LOGOS_ASSERT_EQ(record.payer, SOURCE);
    LOGOS_ASSERT_EQ(json(record.signers), json({false, false}));

    f.own(SOURCE);
    ffi::success("oracle_create_current_tick_account_plan", plan(true));
    assertOk(f.module.createCurrentTickAccount(createRequest(SOURCE)));
    LOGOS_ASSERT_EQ(f.lez().submissions.back().payer, SOURCE);
}

LOGOS_TEST(a_plan_for_another_program_is_not_sent) {
    Fixture f;
    json other = plan(false);
    other["plan"]["actorPrograms"] = {AMM, CLOCK_PROGRAM};
    ffi::success("oracle_publish_price_plan", other);
    assertError(f.module.publishPrice(keeperRequest()), "backend_error");
    LOGOS_ASSERT_TRUE(f.lez().submissions.empty());
}

LOGOS_TEST(wallet_replies_map_to_stable_errors) {
    Fixture f;
    ffi::success("oracle_publish_price_plan", plan(false));
    f.lez().submission_reply = R"({"success":false,"error":"wallet FFI error 26"})";
    const json refused = f.module.publishPrice(keeperRequest());
    assertError(refused, "transaction_refused");
    LOGOS_ASSERT_EQ(refused.at("reason"), json("wallet FFI error 26"));

    f.lez().submission_reply = R"({"success":true})";
    assertError(f.module.publishPrice(keeperRequest()), "wallet_submission_failed");
    f.lez().submission_reply = "not json";
    assertError(f.module.publishPrice(keeperRequest()), "wallet_submission_failed");
    f.lez().submission_fails = true;
    assertError(f.module.publishPrice(keeperRequest()), "wallet_submission_failed");
}
