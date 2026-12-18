#include "oracle_transaction.h"

#include <cstdint>
#include <limits>
#include <string>

#include <logos_test.h>
#include <nlohmann/json.hpp>

using oracle_module::detail::jsonMessageBytes;
using oracle_module::detail::parseTransactionPlan;
using oracle_module::detail::payerAllowed;
using oracle_module::detail::TransactionPlan;

namespace {

const std::string PROGRAM = std::string(64, 'a');
const std::string SENDER = std::string(64, 'b');
const std::string RECIPIENT = std::string(64, 'c');
const std::string OUTSIDER = std::string(64, 'd');
const std::string CLOCK_PROGRAM = std::string(64, 'e');

// An update plan as oracle_ffi returns it: the source's current tick (it signs), then the
// clock's actor.
nlohmann::json transferPlan() {
    return {
        {"programId", PROGRAM},
        {"accountIds", {SENDER, RECIPIENT}},
        {"rootMention", 0},
        {"signingRequirements", {true, false}},
        {"actorPrograms", {PROGRAM, CLOCK_PROGRAM}},
        {"message", {2, 7, 9}},
    };
}

bool parses(const nlohmann::json& plan) {
    TransactionPlan out;
    return parseTransactionPlan(plan, PROGRAM, out);
}

}  // namespace

LOGOS_TEST(message_bytes_pass_bytes_through) {
    const nlohmann::json input = nlohmann::json::array(
        {std::uint64_t{0}, std::uint64_t{1},
         std::uint64_t{std::numeric_limits<std::uint8_t>::max()}});

    const auto actual = jsonMessageBytes(input);
    const std::vector<std::uint8_t> expected = {0x00, 0x01, 0xff};
    LOGOS_ASSERT_EQ(actual.size(), expected.size());
    for (std::size_t i = 0; i < expected.size(); ++i) {
        LOGOS_ASSERT_EQ(actual[i], expected[i]);
    }
}

LOGOS_TEST(message_bytes_reject_negative_element) {
    LOGOS_ASSERT_TRUE(jsonMessageBytes(nlohmann::json::array({std::int64_t{-1}})).empty());
}

LOGOS_TEST(message_bytes_reject_element_above_a_byte) {
    const nlohmann::json input = nlohmann::json::array(
        {std::uint64_t{std::numeric_limits<std::uint8_t>::max()} + 1});
    LOGOS_ASSERT_TRUE(jsonMessageBytes(input).empty());
}

LOGOS_TEST(message_bytes_reject_partial_invalid_input) {
    LOGOS_ASSERT_TRUE(jsonMessageBytes(nlohmann::json::array({std::uint64_t{1}, 1.5})).empty());
}

LOGOS_TEST(message_bytes_reject_non_array) {
    LOGOS_ASSERT_TRUE(jsonMessageBytes(nlohmann::json::object({{"byte", 1}})).empty());
}

LOGOS_TEST(plan_becomes_the_send_arguments) {
    TransactionPlan out;
    LOGOS_ASSERT_TRUE(parseTransactionPlan(transferPlan(), PROGRAM, out));
    LOGOS_ASSERT_EQ(out.accountIds.size(), std::size_t{2});
    LOGOS_ASSERT_EQ(out.accountIds[0], SENDER);
    LOGOS_ASSERT_EQ(out.accountIds[1], RECIPIENT);
    LOGOS_ASSERT_EQ(out.rootMention, std::uint64_t{0});
    LOGOS_ASSERT_TRUE(out.signingRequirements[0]);
    LOGOS_ASSERT_FALSE(out.signingRequirements[1]);
    LOGOS_ASSERT_EQ(out.actorPrograms[0], PROGRAM);
    LOGOS_ASSERT_EQ(out.actorPrograms[1], CLOCK_PROGRAM);
    LOGOS_ASSERT_EQ(out.message.size(), std::size_t{3});
    LOGOS_ASSERT_EQ(out.message[0], std::uint8_t{2});
}

// lez_core rejects an empty actor program on the public path, so every mention must name
// one; the message goes to the oracle's actor.
LOGOS_TEST(plan_must_send_to_the_configured_program_and_name_every_actor) {
    TransactionPlan out;
    LOGOS_ASSERT_FALSE(parseTransactionPlan(transferPlan(), OUTSIDER, out));

    auto plan = transferPlan();
    plan["actorPrograms"] = {PROGRAM, ""};
    LOGOS_ASSERT_FALSE(parses(plan));
    plan["actorPrograms"] = {PROGRAM, std::string(64, 'E')};
    LOGOS_ASSERT_FALSE(parses(plan));
    plan["actorPrograms"] = {OUTSIDER, PROGRAM};
    LOGOS_ASSERT_FALSE(parses(plan));
    plan["actorPrograms"] = {PROGRAM};
    LOGOS_ASSERT_FALSE(parses(plan));
    plan["actorPrograms"] = {PROGRAM, PROGRAM};
    LOGOS_ASSERT_TRUE(parses(plan));

    plan = transferPlan();
    plan["programId"] = OUTSIDER;
    LOGOS_ASSERT_FALSE(parses(plan));
}

LOGOS_TEST(plan_rejects_inconsistent_shapes) {
    auto plan = transferPlan();
    plan["rootMention"] = 2;
    LOGOS_ASSERT_FALSE(parses(plan));
    plan["rootMention"] = -1;
    LOGOS_ASSERT_FALSE(parses(plan));

    plan = transferPlan();
    plan["signingRequirements"] = {true};
    LOGOS_ASSERT_FALSE(parses(plan));

    plan = transferPlan();
    plan["message"] = nlohmann::json::array();
    LOGOS_ASSERT_FALSE(parses(plan));

    plan = transferPlan();
    plan["accountIds"] = {SENDER, SENDER};
    LOGOS_ASSERT_FALSE(parses(plan));
    plan["accountIds"] = {SENDER, std::string(64, '0')};
    LOGOS_ASSERT_FALSE(parses(plan));
    plan["accountIds"] = {SENDER, std::string(64, 'C')};
    LOGOS_ASSERT_FALSE(parses(plan));

    plan = transferPlan();
    plan.erase("message");
    LOGOS_ASSERT_FALSE(parses(plan));
    LOGOS_ASSERT_FALSE(parses(nlohmann::json::array()));
}

LOGOS_TEST(payer_is_a_signer_or_an_outsider_but_not_a_silent_mention) {
    TransactionPlan out;
    LOGOS_ASSERT_TRUE(parseTransactionPlan(transferPlan(), PROGRAM, out));
    LOGOS_ASSERT_TRUE(payerAllowed(out, SENDER));
    LOGOS_ASSERT_TRUE(payerAllowed(out, OUTSIDER));
    LOGOS_ASSERT_FALSE(payerAllowed(out, RECIPIENT));
    LOGOS_ASSERT_FALSE(payerAllowed(out, std::string(64, '0')));
    LOGOS_ASSERT_FALSE(payerAllowed(out, ""));
}
