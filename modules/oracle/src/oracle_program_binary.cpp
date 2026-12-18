#include "oracle_program_binary.h"

#include <algorithm>
#include <cctype>

namespace oracle_module::detail {

namespace {

constexpr std::size_t ID_HEX_LENGTH = 64;
// `LoaderEntry::Header`'s Borsh tag, and `immutable == true`.
constexpr char HEADER_TAG_HEX[] = "00";
constexpr char IMMUTABLE_HEX[] = "01";
constexpr std::size_t BYTE_HEX_LENGTH = 2;
// Tag, image_id, program_first_segment, immutable.
constexpr std::size_t HEADER_HEX_LENGTH = BYTE_HEX_LENGTH + 2 * ID_HEX_LENGTH + BYTE_HEX_LENGTH;

std::string lowercase(std::string value) {
    std::transform(value.begin(), value.end(), value.begin(),
                   [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return value;
}

}  // namespace

bool binaryMatchesProgramHeader(const std::string& image_id_hex,
                                const std::string& loader_state_hex) {
    const std::string image_id = lowercase(image_id_hex);
    if (image_id.size() != ID_HEX_LENGTH
        || !std::all_of(image_id.begin(), image_id.end(), [](unsigned char c) {
               return std::isxdigit(c) != 0;
           })) {
        return false;
    }
    const std::string header = lowercase(loader_state_hex);
    return header.size() == HEADER_HEX_LENGTH
        && header.compare(0, BYTE_HEX_LENGTH, HEADER_TAG_HEX) == 0
        && header.compare(BYTE_HEX_LENGTH, ID_HEX_LENGTH, image_id) == 0
        && header.compare(HEADER_HEX_LENGTH - BYTE_HEX_LENGTH, BYTE_HEX_LENGTH, IMMUTABLE_HEX) == 0;
}

}  // namespace oracle_module::detail
