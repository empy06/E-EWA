#ifdef _MSC_VER
#pragma once
#endif

#ifndef _PREPROC_C_HPP
#define _PREPROC_C_HPP

#include <Poseidon/IO/PreprocC/IPreproc.hpp>

namespace Poseidon
{

class CPreprocessorFunctions final : public PreprocessorFunctions
{
  public:
    [[nodiscard]] bool Preprocess(QOStream& out, const char* name) override;
};

#if POSEIDON_USE_RUST
// Returns 0, or what prs_preprocess returns for an error. relativeIncludes: also look for
// included files next to the including one, as for configs but not for scripts.
[[nodiscard]] int PreprocessWithRust(QOStream& out, const char* name, bool relativeIncludes);
#endif

} // namespace Poseidon

using Poseidon::CPreprocessorFunctions;

#endif
