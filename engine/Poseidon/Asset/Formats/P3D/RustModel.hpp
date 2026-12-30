#pragma once

#include <Poseidon/World/Model/Model.hpp>
#include <string>

#if POSEIDON_USE_RUST

namespace Poseidon::Asset::Formats
{

// Load an MLOD or ODOL model with the Rust port. Throws std::runtime_error if it is damaged.
Poseidon::Model::Model LoadModelWithRust(bool isOdol, const char* data, int size, const std::string& sourcePath);

} // namespace Poseidon::Asset::Formats

#endif // POSEIDON_USE_RUST
