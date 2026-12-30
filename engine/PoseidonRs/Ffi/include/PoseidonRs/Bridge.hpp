#pragma once

// What the C++ side of the interface in PoseidonRs.h has in common.

#include <PoseidonRs/PoseidonRs.h>

#include <Poseidon/IO/Streams/QStream.hpp>

#include <cstdlib>
#include <cstring>
#include <istream>
#include <string>
#include <type_traits>
#include <vector>

namespace Poseidon::Rust
{

inline const uint8_t* Bytes(const void* data)
{
    return static_cast<const uint8_t*>(data);
}

// A prs_write_fn whose context is a std::string or a std::vector of bytes.
template <class Container>
void Append(void* context, const uint8_t* data, size_t size)
{
    auto& out = *static_cast<Container*>(context);
    out.insert(out.end(), data, data + size);
}

// Lets Rust read from a QIStream, which is left as if C++ had read from it.
class Stream
{
  public:
    explicit Stream(QIStream& in) : _in(in)
    {
        const int pos = in.tellg();
        _stream.data = Bytes(in.act() - pos);
        _stream.size = static_cast<size_t>(pos) + (in.rest() > 0 ? in.rest() : 0);
        _stream.pos = pos;
        _stream.fail = in.fail();
        _stream.eof = in.eof();
    }
    ~Stream()
    {
        _in.seekg(static_cast<int>(_stream.pos), QIOS::beg);
        if (_stream.eof)
        {
            _in.get();
        }
        if (_stream.fail)
        {
            _in.seekg(-1, QIOS::beg); // refused, which sets fail and nothing else
        }
    }
    Stream(const Stream&) = delete;
    Stream& operator=(const Stream&) = delete;

    operator prs_stream*() { return &_stream; }

  private:
    QIStream& _in;
    prs_stream _stream{};
};

// Takes the values of a Rust reply apart, in the order in which Rust put them in.
class Reply
{
  public:
    static void Write(void* reply, const uint8_t* data, size_t size)
    {
        Append<std::string>(&static_cast<Reply*>(reply)->_data, data, size);
    }

    void Read(void* to, size_t size)
    {
        if (size > 0)
        {
            memcpy(to, Take(size), size);
        }
    }
    template <class Type>
    Type Get()
    {
        Type value;
        Read(&value, sizeof(value));
        return value;
    }
    uint32_t Count() { return Get<uint32_t>(); }
    int32_t Int() { return Get<int32_t>(); }
    float Float() { return Get<float>(); }
    std::string Text()
    {
        const uint32_t size = Count();
        return std::string(Take(size), size);
    }
    // Elements that consist of the same bytes on both sides.
    template <class Type>
    void Array(std::vector<Type>& to)
    {
        static_assert(std::is_trivially_copyable_v<Type>);
        to.resize(Count());
        Read(to.data(), to.size() * sizeof(Type));
    }

    // Everything, for replies that are only text.
    const std::string& Data() const { return _data; }

  private:
    const char* Take(size_t size)
    {
        if (size > _data.size() - _pos)
        {
            std::abort(); // the two sides disagree about the layout
        }
        const char* data = _data.data() + _pos;
        _pos += size;
        return data;
    }

    std::string _data;
    size_t _pos = 0;
};

// The rest of a standard stream. A folder that could be opened as a file counts as empty.
inline std::string ReadAll(std::istream& in)
{
    std::string data;
    char part[16 * 1024];
    do
    {
        in.read(part, sizeof(part));
        data.append(part, static_cast<size_t>(in.gcount()));
    } while (in);
    return data;
}

} // namespace Poseidon::Rust
