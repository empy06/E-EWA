
#include <Poseidon/IO/PreprocC/PreprocC.hpp>
#include <Poseidon/IO/PreprocC/Preproc.h>

#include <Poseidon/IO/Streams/QBStream.hpp>
#include <string>
#include <vector>
#include <string.h>
#include <Poseidon/Foundation/Framework/AppFrame.hpp>

#if POSEIDON_USE_RUST
#include <PoseidonRs/PoseidonRs.h>
#endif

namespace Poseidon
{
#if POSEIDON_USE_RUST
static bool OpenForRust(void*, const uint8_t* name, size_t nameSize, prs_write_fn reply, void* replyContext)
{
    const std::string filename(reinterpret_cast<const char*>(name), nameSize);
    if (!QIFStreamB::FileExist(filename.c_str()))
    {
        return false;
    }
    QIFStreamB file;
    file.AutoOpen(filename.c_str());
    if (file.rest() > 0)
    {
        reply(replyContext, reinterpret_cast<const uint8_t*>(file.act()), file.rest());
    }
    return true;
}

int PreprocessWithRust(QOStream& out, const char* name, bool relativeIncludes)
{
    if (!QIFStreamB::FileExist(name))
    {
        return prStreamOpenError;
    }
    QIFStreamB file;
    file.AutoOpen(name);
    const auto write = [](void* context, const uint8_t* data, size_t size)
    { static_cast<QOStream*>(context)->write(data, static_cast<int>(size)); };
    return prs_preprocess(reinterpret_cast<const uint8_t*>(name), strlen(name),
                          reinterpret_cast<const uint8_t*>(file.act()), file.rest() > 0 ? file.rest() : 0,
                          relativeIncludes, OpenForRust, nullptr, write, &out);
}

bool CPreprocessorFunctions::Preprocess(QOStream& out, const char* name)
{
    if (const int error = PreprocessWithRust(out, name, true))
    {
        Poseidon::Foundation::ErrorMessage("Preprocessor failed on file %s - error %d.", name,
                                           error == -2 ? static_cast<int>(prNoError) : error);
        return false;
    }
    return true;
}
#else
class Preprocessor : public Preproc
{
    std::vector<std::string> _includeStack;

    static std::string DirectoryOf(const char* path)
    {
        const char* slash = strrchr(path, '/');
        if (!slash)
            slash = strrchr(path, '\\');
        if (!slash)
            return {};
        return std::string(path, slash - path);
    }

  protected:
    QIStream* OnEnterInclude(const char* filename) override
    {
        std::string resolved = filename;
        if (!QIFStreamB::FileExist(resolved.c_str()) && !_includeStack.empty())
        {
            std::string dir = DirectoryOf(_includeStack.back().c_str());
            if (!dir.empty())
            {
                resolved = dir + "/" + filename;
            }
        }

        if (!QIFStreamB::FileExist(resolved.c_str()))
        {
            return nullptr;
        }

        QIFStreamB* stream = new QIFStreamB();
        stream->AutoOpen(resolved.c_str());
        _includeStack.push_back(resolved);
        return stream;
    }
    void OnExitInclude(QIStream* stream) override
    {
        if (!_includeStack.empty())
        {
            _includeStack.pop_back();
        }
        if (stream)
        {
            delete static_cast<QIFStreamB*>(stream);
        }
    }
};

bool CPreprocessorFunctions::Preprocess(QOStream& out, const char* name)
{
    Preprocessor preprocessor;
    if (!preprocessor.Process(&out, name))
    {
        Poseidon::Foundation::ErrorMessage("Preprocessor failed on file %s - error %d.", name, preprocessor.error);
        return false;
    }
    return true;
}
#endif // POSEIDON_USE_RUST

} // namespace Poseidon
