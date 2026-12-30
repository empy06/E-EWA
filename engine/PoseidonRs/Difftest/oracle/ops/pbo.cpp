#include "Oracle.hpp"

#include <Poseidon/IO/PackFiles.hpp>
#include <Poseidon/IO/Streams/QBStream.hpp>

namespace Poseidon
{
IFilebankEncryption* CreateEncryptXOR1024(const void* context);
}

using namespace Poseidon;

// The engine's cipher copies as many bytes as the header asks for, even past the end of its
// input. Fail cleanly in that case; the Rust port defines it as a decode failure.
class CheckedXOR1024 : public IFilebankEncryption
{
    Ref<IFilebankEncryption> _cipher = CreateEncryptXOR1024(nullptr);

  public:
    bool Decode(char* dst, long size, QIStream& in) override
    {
        if (size > in.rest())
        {
            memset(dst, 0, size);
            return false;
        }
        return _cipher->Decode(dst, size, in);
    }
    void Encode(QOStream& out, const char* src, long size) override { _cipher->Encode(out, src, size); }
};

ORACLE_OP(pbo_read)
{
    RegisterFilebankEncryption("XOR1024", [](const void*) -> IFilebankEncryption* { return new CheckedXOR1024; });
    // QFBank::open appends ".pbo" to the name it is given.
    std::string name = in.path;
    if (name.ends_with(".pbo"))
    {
        name.resize(name.size() - 4);
    }
    QFBank bank;
    out.Int("open", bank.open(RString(name.c_str())));
    const bool loaded = bank.Load();
    out.Int("load", loaded);
    if (!loaded)
    {
        return;
    }
    for (const char* property : {"encryption", "prefix", "product"})
    {
        const RString& value = bank.GetProperty(property);
        out.Text(property, std::string_view(value, value.GetLength()));
    }
    struct Context
    {
        QFBank& bank;
        Oracle::Dump& out;
        int64_t fileSize;
    } context{bank, out, static_cast<int64_t>(in.data.size())};
    bank.ForEach(
        [](const FileInfoO& info, const FileBankType*, void* opaque)
        {
            auto& [bank, out, fileSize] = *static_cast<Context*>(opaque);
            out.Text("name", std::string_view(info.name, info.name.GetLength()));
            out.Int("magic", info.compressedMagic);
            out.Int("uncompressed", info.uncompressedSize);
            out.Int("offset", info.startOffset);
            out.Int("time", info.time);
            out.Int("length", info.length);
            if (info.compressedMagic != 0 && (info.startOffset < 0 || info.length < 0 ||
                                              int64_t{info.startOffset} + info.length > fileSize))
            {
                // C++ would decode uninitialised memory after the end of the file.
                out.Int("past end", 1);
                return;
            }
            Ref<IFileBuffer> data = bank.Read(info.name);
            if (data)
            {
                out.Blob("data", data->GetData(), data->GetSize());
            }
            else
            {
                out.Int("data", -1);
            }
        },
        &context);
}

// Input: any file. The folder to pack is <input>.src, prepared by the Rust side.
ORACLE_OP(pbo_pack)
{
    const std::string dir = in.path + ".src";
    const QFProperty properties[] = {{"encryption", "XOR1024"}, {"prefix", "a\\b"}};
    for (int mode = 0; mode < 2; mode++)
    {
        QOStream packed;
        FileBankManager().Create(packed, dir.c_str(), mode == 1);
        out.Blob(mode ? "compressed" : "stored", packed.str(), packed.pcount());
    }
    QOStream named;
    FileBankManager().Create(named, dir.c_str(), true, true, nullptr, DefFileBankNoCompress, properties + 1, 1);
    out.Blob("properties", named.str(), named.pcount());
    Ref<IFilebankEncryption> cipher = CreateEncryptXOR1024(nullptr);
    QOStream encrypted;
    FileBankManager().Create(encrypted, dir.c_str(), cipher, properties, 2);
    out.Blob("encrypted", encrypted.str(), encrypted.pcount());
}
