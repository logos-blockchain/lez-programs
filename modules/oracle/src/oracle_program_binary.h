#pragma once

#include <string>

namespace oracle_module::detail {

// Whether a binary's ImageID (hex, 32 bytes) is the bytecode deployed behind an
// immutable program header. A program lives at the account its header was deployed
// to, so the ImageID is not the address. `loader_state_hex` is the program loader's
// actor state on the header account: a Borsh `LoaderEntry`, tag 0 for `Header`, then
// the `ProgramHeader`: `image_id` ([u32; 8], little-endian words -- the same bytes as
// the ImageID), `program_first_segment` and `immutable`. A mutable header can be
// updated to other bytecode at the same address, so it never matches.
bool binaryMatchesProgramHeader(const std::string& image_id_hex,
                                const std::string& loader_state_hex);

}  // namespace oracle_module::detail
