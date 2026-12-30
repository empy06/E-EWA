#include <Poseidon/IO/Streams/QBStream.hpp>
#include <string.h>
#if POSEIDON_USE_RUST
#include <PoseidonRs/Bridge.hpp>
#endif

namespace Poseidon
{

#if POSEIDON_USE_RUST

class FilebankEncryptionXOR1024 : public IFilebankEncryption
{
  public:
    bool Decode(char* dst, long lensb, QIStream& in) override
    {
        std::string plain;
        if (lensb < 0 ||
            !prs_xor1024_decode(Rust::Bytes(in.act()), in.rest(), lensb, Rust::Append<std::string>, &plain))
        {
            return false;
        }
        plain.copy(dst, plain.size());
        return true;
    }
    void Encode(QOStream& out, const char* dst, long lensb) override
    {
        std::string encoded;
        prs_xor1024_encode(Rust::Bytes(dst), lensb, Rust::Append<std::string>, &encoded);
        out.write(encoded.data(), static_cast<int>(encoded.size()));
    }
};

IFilebankEncryption* CreateEncryptXOR1024(const void* /*context*/)
{
    return new FilebankEncryptionXOR1024;
}

#else

class FilebankEncryptionXOR1024 : public IFilebankEncryption
{
    char _password;

  public:
    FilebankEncryptionXOR1024(char password);
    bool Decode(char* dst, long lensb, QIStream& in);
    void Encode(QOStream& out, const char* dst, long lensb);
};

FilebankEncryptionXOR1024::FilebankEncryptionXOR1024(char password) : _password(password) {}

bool FilebankEncryptionXOR1024::Decode(char* dst, long lensb, QIStream& in)
{
    memcpy(dst, in.act(), lensb);
    for (int i = 0; i < lensb; i++)
    {
        dst[i] ^= _password + i;
    }
    return true;
}

void FilebankEncryptionXOR1024::Encode(QOStream& out, const char* dst, long lensb)
{
    int i;
    for (i = 0; i < lensb; i++)
    {
        out.put(dst[i] ^ (_password + i));
    }
    const int mask = 1024 - 1;
    while ((i & mask) != 0)
    {
        out.put(0);
        i++;
    }
}

IFilebankEncryption* CreateEncryptXOR1024(const void* /*context*/)
{
    // XOR uses a fixed key; context is ignored
    char key = 'a';
    return new FilebankEncryptionXOR1024(key);
}

#endif

} // namespace Poseidon
