#pragma once

#if POSEIDON_USE_RUST

#include <PoseidonRs/GL33.h>

namespace Poseidon
{

// The part of the backend that is in Rust. Made with the first call.
prs_gl33* RustGL33();

} // namespace Poseidon

#endif
