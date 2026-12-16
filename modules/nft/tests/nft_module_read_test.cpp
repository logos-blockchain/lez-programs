#include "test_support.h"

#include <algorithm>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <string>

using namespace nft_test;

namespace {

// A program binary on disk; the FFI mock reports IMAGE_ID for it.
struct BinaryFile {
    std::filesystem::path path =
        std::filesystem::temp_directory_path() / "nft_module_test_program.bin";
    BinaryFile() { std::ofstream(path, std::ios::binary) << "\x01\x02\xab"; }
    ~BinaryFile() { std::filesystem::remove(path); }
};

struct BinaryFixture : Fixture {
    BinaryFile binary;
    ScopedEnv bin_env{"NFT_PROGRAM_BIN", binary.path.c_str()};
    BinaryFixture() { ffi::success("nft_program_id", {{"imageId", IMAGE_ID}}); }
};

int readsOf(const TestLezCore& lez, const std::string& id) {
    return static_cast<int>(std::count(lez.reads.begin(), lez.reads.end(), id));
}

}  // namespace

LOGOS_TEST(program_info_needs_the_program_id) {
    Fixture f;
    ScopedEnv unset{"NFT_PROGRAM_ID", nullptr};
    assertError(f.module.programInfo(), "config_missing");

    // A binary alone yields an ImageID, which is not an address.
    BinaryFile binary;
    ScopedEnv bin_env{"NFT_PROGRAM_BIN", binary.path.c_str()};
    assertError(f.module.programInfo(), "config_missing");
}

LOGOS_TEST(program_info_rejects_an_invalid_program_id) {
    Fixture f;
    ScopedEnv bad{"NFT_PROGRAM_ID", "not-an-id"};
    assertError(f.module.programInfo(), "config_invalid");
}

LOGOS_TEST(program_info_without_a_binary_reports_no_image_id) {
    Fixture f;
    const json info = f.module.programInfo();
    assertOk(info);
    LOGOS_ASSERT_EQ(info.at("programIdHex"), json(PROGRAM));
    LOGOS_ASSERT_EQ(info.at("programId"), json("b58:" + PROGRAM));
    LOGOS_ASSERT_EQ(info.at("imageIdHex"), json(""));
    LOGOS_ASSERT_EQ(ffi::calls("nft_program_id"), 0);
}

LOGOS_TEST(program_info_accepts_the_binary_behind_an_immutable_header) {
    BinaryFixture f;
    f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, true);
    const json info = f.module.programInfo();
    assertOk(info);
    LOGOS_ASSERT_EQ(info.at("imageIdHex"), json(IMAGE_ID));
    LOGOS_ASSERT_EQ(ffi::lastRequest("nft_program_id").at("elf"), json("0102ab"));

    // An immutable header can't change, so the result is kept.
    assertOk(f.module.programInfo());
    LOGOS_ASSERT_EQ(readsOf(f.lez(), PROGRAM), 1);
    LOGOS_ASSERT_EQ(ffi::calls("nft_program_id"), 1);
}

// A mutable header can be updated to other bytecode at the same address.
LOGOS_TEST(program_info_rejects_a_matching_mutable_header) {
    BinaryFixture f;
    f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, false);
    assertError(f.module.programInfo(), "config_invalid");
}

LOGOS_TEST(program_info_rejects_a_binary_that_is_not_the_deployed_bytecode) {
    BinaryFixture f;
    f.lez().accounts[PROGRAM] = headerReply(std::string(64, 'b'), true);
    assertError(f.module.programInfo(), "config_invalid");
}

// Configured but unusable is config_invalid; a header that couldn't be read is a backend error.
LOGOS_TEST(program_info_rejects_an_unreadable_header_or_binary) {
    {
        BinaryFixture f;  // no header account at NFT_PROGRAM_ID
        assertError(f.module.programInfo(), "config_invalid");
    }
    {
        BinaryFixture f;
        f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, true);
        f.lez().failing_reads.insert(PROGRAM);
        assertError(f.module.programInfo(), "backend_error");
    }
    {
        BinaryFixture f;
        f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, true);
        ffi::failure("nft_program_id", "bad_request");
        assertError(f.module.programInfo(), "config_invalid");
    }
    {
        Fixture f;
        ScopedEnv missing{"NFT_PROGRAM_BIN", "/nonexistent/nft.bin"};
        f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, true);
        assertError(f.module.programInfo(), "config_invalid");
    }
}

// A failed configuration isn't cached: it may become available later.
LOGOS_TEST(program_info_retries_after_a_failure) {
    BinaryFixture f;
    assertError(f.module.programInfo(), "config_invalid");
    f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, true);
    assertOk(f.module.programInfo());
}

LOGOS_TEST(inspect_returns_the_decoded_account) {
    Fixture f;
    f.lez().accounts[DEFINITION] = nftAccount();
    ffi::success("nft_decode_definition", {{"name", "Art"}});
    const json result = f.module.inspectDefinition(DEFINITION);
    assertOk(result);
    LOGOS_ASSERT_EQ(result.at("definition"), json({{"name", "Art"}}));
    const json request = ffi::lastRequest("nft_decode_definition");
    LOGOS_ASSERT_EQ(request.at("nftProgramId"), json(PROGRAM));
    LOGOS_ASSERT_EQ(request.at("definition").at("id"), json(DEFINITION));

    f.lez().accounts[HOLDING] = nftAccount();
    ffi::success("nft_decode_holding", {{"kind", "copy"}});
    LOGOS_ASSERT_EQ(f.module.inspectHolding(HOLDING).at("holding"), json({{"kind", "copy"}}));
}

LOGOS_TEST(inspect_accepts_base58_and_rejects_bad_ids) {
    Fixture f;
    f.lez().base58["definition-b58"] = DEFINITION;
    f.lez().accounts[DEFINITION] = nftAccount();
    ffi::success("nft_decode_definition", json::object());
    assertOk(f.module.inspectDefinition("definition-b58"));
    assertError(f.module.inspectDefinition("unknown-b58"), "invalid_account_id");
    assertError(f.module.inspectDefinition(std::string(64, '0')), "invalid_account_id");
    assertError(f.module.inspectDefinition(""), "invalid_account_id");
}

LOGOS_TEST(inspect_reports_unknown_accounts_and_failed_reads) {
    Fixture f;
    assertError(f.module.inspectDefinition(DEFINITION), "account_read_failed");
    f.lez().failing_reads.insert(HOLDING);
    assertError(f.module.inspectHolding(HOLDING), "backend_error");
    f.lez().accounts[MASTER] = "{not json";
    assertError(f.module.inspectHolding(MASTER), "backend_error");
    LOGOS_ASSERT_EQ(ffi::calls("nft_decode_definition") + ffi::calls("nft_decode_holding"), 0);
}

LOGOS_TEST(inspect_passes_stable_decode_errors_and_hides_others) {
    Fixture f;
    f.lez().accounts[DEFINITION] = nftAccount();
    ffi::failure("nft_decode_definition", "nft_program_mismatch");
    assertError(f.module.inspectDefinition(DEFINITION), "nft_program_mismatch");
    ffi::failure("nft_decode_definition", "something_internal");
    assertError(f.module.inspectDefinition(DEFINITION), "backend_error");
    ffi::reset();  // a null reply
    assertError(f.module.inspectDefinition(DEFINITION), "backend_error");
}

LOGOS_TEST(inspect_without_configuration_is_config_missing) {
    Fixture f;
    ScopedEnv unset{"NFT_PROGRAM_ID", nullptr};
    assertError(f.module.inspectDefinition(DEFINITION), "config_missing");
    assertError(f.module.walletNftAccounts(), "config_missing");
}

LOGOS_TEST(every_method_reports_an_invalid_configuration) {
    BinaryFixture f;
    f.lez().accounts[PROGRAM] = headerReply(IMAGE_ID, false);
    assertError(f.module.inspectDefinition(DEFINITION), "config_invalid");
    assertError(f.module.walletNftAccounts(), "config_invalid");
    assertError(f.module.transfer(HOLDING, RECIPIENT, PAYER), "config_invalid");
}

LOGOS_TEST(wallet_accounts_lists_decoded_public_accounts_sorted) {
    Fixture f;
    // Unordered, with a duplicate, a private account and an account without NFT state.
    f.lez().inventory = json::array({walletAccount(MASTER), walletAccount(DEFINITION),
                                     walletAccount(MASTER), walletAccount(HOLDING, false),
                                     walletAccount(RECIPIENT), walletAccount(PAYER)});
    f.lez().accounts[DEFINITION] = nftAccount();
    f.lez().accounts[MASTER] = nftAccount();
    f.lez().accounts[RECIPIENT] = accountReply(std::string(64, '9'), "00");
    // PAYER is unknown to the sequencer.
    ffi::successFor("nft_decode_account", DEFINITION, {{"accountIdHex", DEFINITION}});
    ffi::successFor("nft_decode_account", MASTER, {{"accountIdHex", MASTER}});
    ffi::failureFor("nft_decode_account", RECIPIENT, "nft_program_mismatch");

    const json result = f.module.walletNftAccounts();
    assertOk(result);
    LOGOS_ASSERT_EQ(result.at("accounts"), json::array({{{"accountIdHex", DEFINITION}},
                                                        {{"accountIdHex", MASTER}}}));
    LOGOS_ASSERT_EQ(readsOf(f.lez(), HOLDING), 0);
    LOGOS_ASSERT_EQ(readsOf(f.lez(), MASTER), 1);
}

// A failed read must not look like an account the wallet doesn't hold.
LOGOS_TEST(wallet_accounts_fails_on_a_failed_listing_read_or_reply) {
    {
        Fixture f;
        f.lez().inventory_fails = true;
        assertError(f.module.walletNftAccounts(), "backend_error");
    }
    {
        Fixture f;
        f.own(DEFINITION);
        f.lez().failing_reads.insert(DEFINITION);
        assertError(f.module.walletNftAccounts(), "backend_error");
    }
    {
        Fixture f;
        f.own(DEFINITION);
        f.lez().accounts[DEFINITION] = R"({"nonce":"0"})";
        assertError(f.module.walletNftAccounts(), "backend_error");
    }
}
