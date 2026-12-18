#include "test_support.h"

#include <filesystem>
#include <fstream>
#include <string>

using namespace oracle_test;

namespace {

// A program binary on disk; the FFI mock reports IMAGE_ID for it.
struct BinaryFile {
    std::filesystem::path path =
        std::filesystem::temp_directory_path() / "oracle_module_test_program.bin";
    BinaryFile() { std::ofstream(path, std::ios::binary) << "\x01\x02\xab"; }
    ~BinaryFile() { std::filesystem::remove(path); }
};

struct BinaryFixture : Fixture {
    BinaryFile binary;
    ScopedEnv bin_env{"TWAP_ORACLE_PROGRAM_BIN", binary.path.c_str()};
    BinaryFixture() { ffi::success("oracle_program_id", {{"imageId", IMAGE_ID}}); }
};

}  // namespace

LOGOS_TEST(program_info_needs_the_program_id) {
    Fixture f;
    ScopedEnv unset{"TWAP_ORACLE_PROGRAM_ID", nullptr};
    assertError(f.module.programInfo(), "config_missing");

    // A binary alone yields an ImageID, which is not an address.
    BinaryFile binary;
    ScopedEnv bin_env{"TWAP_ORACLE_PROGRAM_BIN", binary.path.c_str()};
    assertError(f.module.programInfo(), "config_missing");
}

LOGOS_TEST(program_info_rejects_an_invalid_program_id) {
    Fixture f;
    ScopedEnv bad{"TWAP_ORACLE_PROGRAM_ID", "not-an-id"};
    assertError(f.module.programInfo(), "invalid_program_id");
}

LOGOS_TEST(program_info_without_a_binary_reports_no_image_id) {
    Fixture f;
    const json info = f.module.programInfo();
    assertOk(info);
    LOGOS_ASSERT_EQ(info.at("programIdHex"), json(PROGRAM));
    LOGOS_ASSERT_EQ(info.at("programId"), json("b58:" + PROGRAM));
    LOGOS_ASSERT_EQ(info.at("imageIdHex"), json(""));
    LOGOS_ASSERT_EQ(ffi::calls("oracle_program_id"), 0);
}

LOGOS_TEST(program_info_accepts_the_binary_behind_an_immutable_header) {
    BinaryFixture f;
    f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, true);
    const json info = f.module.programInfo();
    assertOk(info);
    LOGOS_ASSERT_EQ(info.at("imageIdHex"), json(IMAGE_ID));
    LOGOS_ASSERT_EQ(ffi::lastRequest("oracle_program_id").at("elf"), json("0102ab"));
}

LOGOS_TEST(program_info_rejects_a_binary_that_is_not_the_deployed_bytecode) {
    BinaryFixture f;
    f.lez().accounts[PROGRAM] = headerReply(std::string(64, 'b'), true);
    assertError(f.module.programInfo(), "program_binary_mismatch");
    // A mutable header could be updated to other bytecode.
    f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, false);
    assertError(f.module.programInfo(), "program_binary_mismatch");
    // No header at all.
    f.lez().accounts.erase(PROGRAM);
    assertError(f.module.programInfo(), "program_binary_mismatch");
}

LOGOS_TEST(program_info_rejects_an_unreadable_header_or_binary) {
    {
        BinaryFixture f;
        f.lez().failing_reads.insert(PROGRAM);
        assertError(f.module.programInfo(), "backend_error");
    }
    {
        BinaryFixture f;
        ffi::failure("oracle_program_id", "invalid_program_binary");
        assertError(f.module.programInfo(), "invalid_program_binary");
    }
    {
        Fixture f;
        ScopedEnv missing{"TWAP_ORACLE_PROGRAM_BIN", "/nonexistent/twap_oracle.bin"};
        assertError(f.module.programInfo(), "invalid_program_binary");
    }
}

LOGOS_TEST(a_selected_program_overrides_the_environment_until_cleared) {
    Fixture f;
    const std::string other(64, '9');
    assertOk(f.module.setOracleProgramId({{"oracleProgramId", other}}));
    LOGOS_ASSERT_EQ(f.module.programInfo().at("programIdHex"), json(other));

    assertError(f.module.setOracleProgramId({{"oracleProgramId", "nope"}}),
                "invalid_program_id");
    LOGOS_ASSERT_EQ(f.module.programInfo().at("programIdHex"), json(other));
    assertError(f.module.setOracleProgramId({{"oracleProgramId", 1}}), "bad_request");
    assertError(f.module.setOracleProgramId(json::object()), "bad_request");

    assertOk(f.module.setOracleProgramId({{"oracleProgramId", ""}}));
    LOGOS_ASSERT_EQ(f.module.programInfo().at("programIdHex"), json(PROGRAM));
}

LOGOS_TEST(feed_addresses_passes_the_normalized_feed_on) {
    Fixture f;
    f.lez().base58["pool"] = SOURCE;
    const json result = f.module.feedAddresses(
        {{"priceSourceId", "pool"}, {"priceSourceProgramId", AMM}, {"windowDurationMs", WINDOW}});
    assertOk(result);
    LOGOS_ASSERT_EQ(result.at("priceAccountIdHex"), json(PRICE));
    const json request = ffi::lastRequest("oracle_feed_addresses");
    LOGOS_ASSERT_EQ(request.at("oracleProgramId"), json(PROGRAM));
    LOGOS_ASSERT_EQ(request.at("priceSourceId"), json(SOURCE));
    LOGOS_ASSERT_EQ(request.at("priceSourceProgramId"), json(AMM));
    LOGOS_ASSERT_EQ(request.at("windowDurationMs"), json(WINDOW));
    // Nothing is read.
    LOGOS_ASSERT_TRUE(f.lez().reads.empty());
}

LOGOS_TEST(feed_addresses_refuses_bad_requests) {
    Fixture f;
    assertError(f.module.feedAddresses(json::object()), "bad_request");
    assertError(f.module.feedAddresses({{"priceSourceId", 1}}), "bad_request");
    assertError(f.module.feedAddresses({{"priceSourceId", SOURCE}, {"windowDurationMs", 2048000}}),
                "bad_request");
    assertError(f.module.feedAddresses({{"priceSourceId", "unknown"}}), "invalid_account_id");
    assertError(
        f.module.feedAddresses({{"priceSourceId", SOURCE}, {"priceSourceProgramId", "unknown"}}),
        "invalid_account_id");
    ffi::failure("oracle_feed_addresses", "invalid_window");
    assertError(f.module.feedAddresses({{"priceSourceId", SOURCE}, {"windowDurationMs", "1"}}),
                "invalid_window");
    // A code the module doesn't know is not passed on.
    ffi::failure("oracle_feed_addresses", "something_internal");
    assertError(f.module.feedAddresses({{"priceSourceId", SOURCE}}), "backend_error");
}

LOGOS_TEST(feed_state_reads_the_feeds_accounts) {
    Fixture f;
    f.lez().accounts[SOURCE] = accountReply(PROGRAM, "00");
    f.lez().failing_reads.insert(PRICE);
    const json state = {{"currentTick", {{"tick", "-5"}}}, {"observations", nullptr},
                        {"price", nullptr}};
    json reply = addresses();
    reply.update(state);
    ffi::success("oracle_feed_state", reply);

    const json result =
        f.module.feedState({{"priceSourceId", SOURCE}, {"windowDurationMs", WINDOW}});
    assertOk(result);
    LOGOS_ASSERT_EQ(result.at("currentTick").at("tick"), json("-5"));
    LOGOS_ASSERT_TRUE(result.at("observations").is_null());
    LOGOS_ASSERT_EQ(result.at("currentTickAccountIdHex"), json(SOURCE));

    // Each read goes to the FFI as lez_core reported it.
    const json request = ffi::lastRequest("oracle_feed_state");
    LOGOS_ASSERT_EQ(request.at("currentTick").at("status"), json("ok"));
    LOGOS_ASSERT_EQ(request.at("currentTick").at("account").at("actor_states")[0].at("program"),
                    json(PROGRAM));
    LOGOS_ASSERT_EQ(request.at("observations").at("status"), json("not_found"));
    LOGOS_ASSERT_EQ(request.at("price").at("status"), json("read_failed"));
}

LOGOS_TEST(a_failed_read_is_not_a_missing_account) {
    Fixture f;
    ffi::success("oracle_feed_addresses", addresses(false));
    ffi::success("oracle_feed_state", addresses(false));
    // lez_core returns nothing for both: the balance read tells them apart.
    assertOk(f.module.feedState({{"priceSourceId", SOURCE}}));
    LOGOS_ASSERT_EQ(ffi::lastRequest("oracle_feed_state").at("currentTick").at("status"),
                    json("not_found"));
    LOGOS_ASSERT_EQ(json(f.lez().balance_reads), json({SOURCE}));

    f.lez().accounts[SOURCE] = accountReply(PROGRAM, "00");
    f.lez().unreadable.insert(SOURCE);
    assertOk(f.module.feedState({{"priceSourceId", SOURCE}}));
    LOGOS_ASSERT_EQ(ffi::lastRequest("oracle_feed_state").at("currentTick").at("status"),
                    json("read_failed"));

    // A creation check gets the same failed read, not a missing account.
    f.own(SOURCE);
    ffi::failure("oracle_create_current_tick_account_plan", "account_read_failed");
    assertError(f.module.createCurrentTickAccount(
                    {{"priceSourceId", SOURCE}, {"initialPrice", "1"}, {"feePayerId", PAYER}}),
                "account_read_failed");
    LOGOS_ASSERT_EQ(ffi::lastRequest("oracle_create_current_tick_account_plan")
                        .at("currentTick")
                        .at("status"),
                    json("read_failed"));
    LOGOS_ASSERT_TRUE(f.lez().submissions.empty());
}

LOGOS_TEST(feed_state_without_a_window_reads_only_the_current_tick) {
    Fixture f;
    ffi::success("oracle_feed_addresses", addresses(false));
    ffi::success("oracle_feed_state", addresses(false));
    assertOk(f.module.feedState({{"priceSourceId", SOURCE}}));
    LOGOS_ASSERT_EQ(f.lez().reads.size(), std::size_t{1});
    const json request = ffi::lastRequest("oracle_feed_state");
    LOGOS_ASSERT_FALSE(request.contains("observations"));
    LOGOS_ASSERT_FALSE(request.contains("price"));

    ffi::failure("oracle_feed_state", "account_read_failed");
    assertError(f.module.feedState({{"priceSourceId", SOURCE}}), "account_read_failed");
}
