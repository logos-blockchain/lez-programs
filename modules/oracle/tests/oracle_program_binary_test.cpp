#include "oracle_program_binary.h"

#include <string>

#include <logos_test.h>

using oracle_module::detail::binaryMatchesProgramHeader;

namespace {

// The loader's actor state on a header account: `LoaderEntry::Header` (tag 00), then
// image_id, first segment account id, immutable flag.
const std::string IMAGE_ID = std::string(62, 'a') + "0f";
const std::string HEADER = "00" + IMAGE_ID + std::string(64, 'c') + "01";

}  // namespace

LOGOS_TEST(binary_matches_the_header_it_was_deployed_behind) {
    LOGOS_ASSERT_TRUE(binaryMatchesProgramHeader(IMAGE_ID, HEADER));
    LOGOS_ASSERT_TRUE(binaryMatchesProgramHeader(std::string(62, 'A') + "0F", HEADER));
    LOGOS_ASSERT_TRUE(binaryMatchesProgramHeader(IMAGE_ID, "00" + std::string(62, 'A') + "0F"
                                                               + std::string(64, '0') + "01"));
}

// A mutable header can be updated to other bytecode at the same address.
LOGOS_TEST(a_mutable_header_does_not_match_even_with_the_same_bytecode) {
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, HEADER.substr(0, 130) + "00"));
}

// Borsh `bool` is 0 or 1, and a header is exactly tag, image_id, segment and flag.
LOGOS_TEST(a_header_with_another_flag_byte_or_trailing_bytes_does_not_match) {
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, HEADER.substr(0, 130) + "02"));
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, HEADER + "00"));
}

LOGOS_TEST(binary_for_other_bytecode_does_not_match) {
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(std::string(64, 'b'), HEADER));
}

// A segment (tag 01) is not a header, whatever bytes follow its tag.
LOGOS_TEST(a_segment_is_not_a_header) {
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, "01" + HEADER.substr(2)));
    // The untagged v0.2.x layout doesn't match either.
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, HEADER.substr(2)));
}

// The program address is chosen at deploy time and is not the ImageID: a header
// whose first segment happens to equal the ImageID must not count as a match.
LOGOS_TEST(image_id_is_compared_with_the_header_not_the_address) {
    const std::string header = "00" + std::string(64, 'd') + IMAGE_ID + "01";
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, header));
}

LOGOS_TEST(truncated_or_empty_inputs_do_not_match) {
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, "00" + IMAGE_ID.substr(0, 62)));
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(IMAGE_ID, ""));
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader("", HEADER));
    LOGOS_ASSERT_FALSE(binaryMatchesProgramHeader(std::string(64, 'z'), std::string(132, 'z')));
}
