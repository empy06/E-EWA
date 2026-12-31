
#include <ctype.h>
#include <Poseidon/Foundation/Common/Win.h>
#include <Poseidon/Foundation/Framework/LogFlags.hpp>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <Poseidon/Foundation/Framework/DebugLog.hpp>
#include <Poseidon/Foundation/Framework/GlobalAlive.hpp>
#include <Poseidon/Foundation/Framework/Log.hpp>
#include <Poseidon/Foundation/Strings/RString.hpp>
#include <Poseidon/Foundation/platform.hpp>
#include <Poseidon/IO/Filesystem/Utf8Paths.hpp>
#include <Poseidon/Network/HttpTestRewrite.hpp>
#include <curl/curl.h>
#include <mutex>
#include <vector>
#if defined _WIN32
#include <winInet.h>
#endif
#if POSEIDON_USE_RUST
#include <PoseidonRs/Bridge.hpp>
#include <PoseidonRs/NetService.h>
#endif

#define BUFFER_SIZE 256
#define AGENT_NAME "BI Agent"

namespace
{
struct CurlDownloadBuffer
{
    std::vector<char>* out;
    size_t maxSize;
    bool exceeded;
};

enum class CurlDownloadStatus
{
    Failed,
    Succeeded,
    Rejected
};

size_t WriteCurlDownloadChunk(char* ptr, size_t size, size_t nmemb, void* userdata)
{
    auto* buffer = static_cast<CurlDownloadBuffer*>(userdata);
    const size_t bytes = size * nmemb;
    if (size != 0 && bytes / size != nmemb)
    {
        buffer->exceeded = true;
        return 0;
    }
    if (buffer->maxSize > 0 && (buffer->out->size() > buffer->maxSize || bytes > buffer->maxSize - buffer->out->size()))
    {
        buffer->exceeded = true;
        return 0;
    }
    buffer->out->insert(buffer->out->end(), ptr, ptr + bytes);
    return bytes;
}

CurlDownloadStatus DownloadFileWithCurl(const char* url, const char* proxyServer, size_t maxSize,
                                        std::vector<char>& out)
{
    out.clear();
    if (url == nullptr || url[0] == 0)
    {
        return CurlDownloadStatus::Failed;
    }

    static std::once_flag curlInitFlag;
    std::call_once(curlInitFlag, [] { curl_global_init(CURL_GLOBAL_DEFAULT); });

    CURL* curl = curl_easy_init();
    if (curl == nullptr)
    {
        return CurlDownloadStatus::Failed;
    }

    const std::string effectiveUrl = Poseidon::ResolveHttpTestUrl(url);
    curl_easy_setopt(curl, CURLOPT_URL, effectiveUrl.c_str());
    curl_easy_setopt(curl, CURLOPT_PROTOCOLS_STR, "http,https,ftp,ftps");
    curl_easy_setopt(curl, CURLOPT_USERAGENT, AGENT_NAME);
    curl_easy_setopt(curl, CURLOPT_FOLLOWLOCATION, 1L);
    curl_easy_setopt(curl, CURLOPT_CONNECTTIMEOUT, 10L);
    curl_easy_setopt(curl, CURLOPT_TIMEOUT, 30L);
    curl_easy_setopt(curl, CURLOPT_NOSIGNAL, 1L);
    CurlDownloadBuffer buffer{&out, maxSize, false};
    curl_easy_setopt(curl, CURLOPT_WRITEFUNCTION, WriteCurlDownloadChunk);
    curl_easy_setopt(curl, CURLOPT_WRITEDATA, &buffer);
    if (proxyServer != nullptr && proxyServer[0] != 0)
    {
        curl_easy_setopt(curl, CURLOPT_PROXY, proxyServer);
    }
    if (const char* caFile = std::getenv("SSL_CERT_FILE"); caFile != nullptr && caFile[0] != 0)
    {
        curl_easy_setopt(curl, CURLOPT_CAINFO, caFile);
    }

    const CURLcode result = curl_easy_perform(curl);
    long statusCode = 0;
    if (result == CURLE_OK)
    {
        curl_easy_getinfo(curl, CURLINFO_RESPONSE_CODE, &statusCode);
    }
    else if (buffer.exceeded)
    {
        LOG_WARN(Network, "XML download '{}' exceeded max size {}", url, maxSize);
    }
    else
    {
        LOG_WARN(Network, "XML download '{}' failed: {}", url, curl_easy_strerror(result));
    }

    curl_easy_cleanup(curl);
    if (result != CURLE_OK || statusCode < 200 || statusCode >= 300)
    {
        if (result == CURLE_OK)
        {
            LOG_WARN(Network, "XML download '{}' returned HTTP {}", url, statusCode);
        }
        out.clear();
        return buffer.exceeded ? CurlDownloadStatus::Rejected : CurlDownloadStatus::Failed;
    }
    if (maxSize > 0 && out.size() > maxSize)
    {
        LOG_WARN(Network, "XML download '{}' exceeded max size {} > {}", url, out.size(), maxSize);
        out.clear();
        return CurlDownloadStatus::Rejected;
    }
    return CurlDownloadStatus::Succeeded;
}
} // namespace

#if defined _WIN32

// HTTP/FTP source wrapped as a stream.
class QIHTTPStream
{
  private:
    HMODULE _library;
    HINTERNET _hSession;
    HINTERNET _hFile;
    char _buffer[BUFFER_SIZE];
    DWORD _pos, _len;
    bool _fail, _eof;

  public:
    QIHTTPStream()
    {
        _pos = 0;
        _len = 0;
        _hSession = nullptr;
        _hFile = nullptr;
        _fail = false;
        _eof = false;
        _library = LoadLibrary("winInet.dll");
    }
    ~QIHTTPStream()
    {
        close();
        FreeLibrary(_library);
    }

    // Open an HTTP/FTP URL. proxyServer is "address:port" or null.
    void open(const char* url, const char* proxyServer);
    void close();
    // Read one char; -1 on error/EOF.
    int get();
    void unget();

    bool fail() const { return _fail; }
    bool eof() const { return _eof; }
};

// winInet entry points resolved at runtime via GetProcAddress.
typedef HINTERNET(CALLBACK* INTERNET_OPEN)(LPCSTR, DWORD, LPCSTR, LPCSTR, DWORD);
typedef BOOL(CALLBACK* INTERNET_CANONICALIZE_URL)(LPCSTR, LPSTR, LPDWORD, DWORD);
typedef BOOL(CALLBACK* INTERNET_CLOSE_HANDLE)(HINTERNET);
typedef BOOL(CALLBACK* INTERNET_READ_FILE)(HINTERNET, LPVOID, DWORD, LPDWORD);
typedef HINTERNET(CALLBACK* INTERNET_OPEN_URL)(HINTERNET, LPCSTR, LPCSTR, DWORD, DWORD, DWORD);

// Note: use async reading instead.
void QIHTTPStream::open(const char* url, const char* proxyServer)
{
// GetProcAddress returns generic FARPROC, needs casting to specific function types
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wcast-function-type-mismatch"

#ifdef NET_LOG_HTTP
#ifdef NET_LOG_BRIEF
    NetLog("HTTP('%s','%s')", url, proxyServer ? proxyServer : "<direct>");
#else
    NetLog("Fetching URL: '%s' via proxy: %s", url, proxyServer ? proxyServer : "<direct>");
#endif
#endif

    if (!_library)
    {
        _fail = true;
        return;
    }

    char proxyOverride[256] = "<local>";
    if (proxyServer && !proxyServer[0])
    {
        proxyServer = nullptr;
    }
    if (!proxyServer)
    {
        // retrieve proxy from registry
        HKEY key;
        BYTE bufferServer[256];
        BYTE bufferOverride[256];
        DWORD sizeServer = sizeof(bufferServer);
        DWORD sizeOverride = sizeof(bufferOverride);
        if (::RegOpenKeyEx(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings", 0,
                           KEY_READ, &key) == ERROR_SUCCESS)
        {
            if (::RegQueryValueEx(key, "ProxyServer", nullptr, nullptr, bufferServer, &sizeServer) == ERROR_SUCCESS)
            {
                proxyServer = (char*)bufferServer;
            }
            if (::RegQueryValueEx(key, "ProxyOverride", nullptr, nullptr, bufferOverride, &sizeOverride) ==
                ERROR_SUCCESS)
            {
                lstrcpynA(proxyOverride, reinterpret_cast<LPCSTR>(bufferOverride), sizeof(proxyOverride));
            }
            ::RegCloseKey(key);
        }
    }

    INTERNET_OPEN internetOpen = (INTERNET_OPEN)GetProcAddress(_library, "InternetOpenA");
    if (!internetOpen)
    {
        _fail = true;
        return;
    }
    const DWORD accessType = proxyServer ? INTERNET_OPEN_TYPE_PROXY : INTERNET_OPEN_TYPE_PRECONFIG;
    _hSession = internetOpen(AGENT_NAME, accessType, proxyServer, proxyServer ? proxyOverride : nullptr, 0);
    if (!_hSession)
    {
        _fail = true;
        DWORD error = GetLastError();
        LOG_DEBUG(Core, "InternetOpen: Error {:x}", error);
        return;
    }

    INTERNET_CANONICALIZE_URL internetCanonicalizeUrl =
        (INTERNET_CANONICALIZE_URL)GetProcAddress(_library, "InternetCanonicalizeUrlA");
    if (!internetCanonicalizeUrl)
    {
        _fail = true;
        return;
    }
    char name[256];
    DWORD size = 256;
    if (!internetCanonicalizeUrl(url, name, &size, 0))
    {
        _fail = true;
        DWORD error = GetLastError();
        LOG_DEBUG(Core, "InternetCanonicalizeUrl: Error {:x}", error);
        return;
    }

#ifdef NET_LOG_HTTP
#ifdef NET_LOG_BRIEF
    NetLog("HTTP:can('%s',%u)", name, (unsigned)size);
#else
    NetLog("Canonical URL: '%s' should be %u chars", name, (unsigned)size);
#endif
#endif

    INTERNET_OPEN_URL internetOpenUrl = (INTERNET_OPEN_URL)GetProcAddress(_library, "InternetOpenUrlA");
    if (!internetOpenUrl)
    {
        _fail = true;
        return;
    }
    _hFile = internetOpenUrl(_hSession, url, nullptr, -1, INTERNET_FLAG_NO_UI | INTERNET_FLAG_RELOAD, 0);
    if (!_hFile)
    {
        _fail = true;
        DWORD error = GetLastError();
        LOG_DEBUG(Core, "InternetOpenUrl: Error {:x}", error);
        return;
    }
#ifdef NET_LOG_HTTP
#ifdef NET_LOG_BRIEF
    NetLog("HTTP:ok");
#else
    NetLog("OK opening URL");
#endif
#endif
}

void QIHTTPStream::close()
{
    if (!_library)
    {
        return;
    }

    INTERNET_CLOSE_HANDLE internetCloseHandle = (INTERNET_CLOSE_HANDLE)GetProcAddress(_library, "InternetCloseHandle");
    if (!internetCloseHandle)
    {
        return;
    }

    if (_hFile)
    {
        internetCloseHandle(_hFile);
        _hFile = nullptr;
    }
    if (_hSession)
    {
        internetCloseHandle(_hSession);
        _hSession = nullptr;
    }
}

int QIHTTPStream::get()
{
    if (_pos >= _len)
    {
        if (_eof || _fail)
        {
            return EOF;
        }
        if (!_library)
        {
            _fail = true;
            return EOF;
        }
        INTERNET_READ_FILE internetReadFile = (INTERNET_READ_FILE)GetProcAddress(_library, "InternetReadFile");
        if (!internetReadFile)
        {
            _fail = true;
            return EOF;
        }
        if (!internetReadFile(_hFile, _buffer, BUFFER_SIZE, &_len))
        {
            _fail = true;
            DWORD error = GetLastError();
            LOG_DEBUG(Core, "InternetReadFile: Error {:x}", error);
            return EOF;
        }
        if (_len == 0)
        {
            _eof = true;
            return EOF;
        }
        _pos = 0;
    }
    return (unsigned char)_buffer[_pos++];
}

#pragma clang diagnostic pop

void QIHTTPStream::unget()
{
    if (_pos == 0)
    {
        Fail("No char to unget");
    }
    else
    {
        _pos--;
    }
}

class BufferedWrite
{
    enum
    {
        BufferSize = 1024
    };
    char _buffer[BufferSize];
    int _used;
    HANDLE _handle;

  public:
    explicit BufferedWrite(HANDLE handle)
    {
        _handle = handle;
        _used = 0;
    }
    ~BufferedWrite() { Flush(); }
    int Put(char c)
    {
        int err = 0;
        if (_used >= BufferSize)
        {
            err = Flush();
        }
        _buffer[_used++] = c;
        return err;
    }
    int Flush()
    {
        if (_used <= 0)
        {
            return 0;
        }
        DWORD w;
        WriteFile(_handle, _buffer, _used, &w, nullptr);
        int ret = (_used == static_cast<int>(w) ? 0 : -1);
        _used = 0;
        return ret;
    }
};

bool DownloadFile(const char* url, const char* filename, const char* proxyServer, size_t maxSize)
{
    std::vector<char> payload;
    const CurlDownloadStatus curlStatus = DownloadFileWithCurl(url, proxyServer, maxSize, payload);
    if (curlStatus == CurlDownloadStatus::Succeeded)
    {
        return Poseidon::WriteFileUtf8(filename, payload.data(), payload.size());
    }
    if (curlStatus == CurlDownloadStatus::Rejected)
    {
        return false;
    }

    QIHTTPStream in;
    in.open(url, proxyServer);
    // On failure, don't create the file.
    if (in.fail())
    {
        return false;
    }
    HANDLE out = CreateFile(filename, GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr);
    if (out == INVALID_HANDLE_VALUE)
    {
        return false;
    }
    BufferedWrite buf(out);
    bool ok = true;
    size_t downloaded = 0;
    int c = in.get();
    while (!in.eof() && !in.fail())
    {
        if (maxSize > 0 && downloaded >= maxSize)
        {
            ok = false;
            break;
        }
        if (buf.Put(c) < 0)
        {
            ok = false;
            break;
        }
        ++downloaded;
        c = in.get();
    }
    buf.Flush();
    CloseHandle(out);
    if (in.fail())
    {
        ok = false;
    }
    if (!ok)
    {
        DeleteFile(filename);
    }

    return ok;
}

#else

bool DownloadFile(const char* url, const char* filename, const char* proxyServer, size_t maxSize)
{
    std::vector<char> payload;
    const CurlDownloadStatus curlStatus = DownloadFileWithCurl(url, proxyServer, maxSize, payload);
    if (curlStatus == CurlDownloadStatus::Succeeded)
    {
        return Poseidon::WriteFileUtf8(filename, payload.data(), payload.size());
    }
    return false;
}

#endif

// Returns memory acquired by GlobalAlloc; caller must GlobalFree it when done.

#ifdef _WIN32

char* DownloadFile(const char* url, size_t& size, const char* proxyServer, size_t maxSize)
{
    size = 0;
    QIHTTPStream in;
    in.open(url, proxyServer);
    // On failure, don't allocate.
    if (in.fail())
    {
        return nullptr;
    }
    int allocated = 64 * 1024;
    int usedSize = 0;
    char* mem = (char*)GlobalAlloc(GMEM_FIXED, allocated);
    if (mem == nullptr)
    {
        return nullptr;
    }
    int c = in.get();
    while (!in.eof() && !in.fail())
    {
        if (maxSize > 0 && static_cast<size_t>(usedSize) >= maxSize)
        {
            GlobalFree(mem);
            return nullptr;
        }
        if (usedSize >= allocated)
        {
            char* newMem = (char*)GlobalAlloc(GMEM_FIXED, allocated * 2);
            if (!newMem)
            {
                GlobalFree(mem);
                return nullptr;
            }
            memcpy(newMem, mem, usedSize);
            GlobalFree(mem);
            mem = newMem;
            allocated *= 2;
        }
        mem[usedSize++] = c;
        c = in.get();
    }
    if (in.fail())
    {
        GlobalFree(mem);
        return nullptr;
    }
    size = usedSize;
    return mem;
}

#else

char* DownloadFile(const char* url, size_t& size, const char* proxyServer, size_t maxSize)
{
    std::vector<char> payload;
    const CurlDownloadStatus curlStatus = DownloadFileWithCurl(url, proxyServer, maxSize, payload);
    if (curlStatus == CurlDownloadStatus::Succeeded)
    {
        size = payload.size();
        char* copy = static_cast<char*>(malloc(size));
        if (copy)
            memcpy(copy, payload.data(), size);
        return copy;
    }
    size = 0;
    return nullptr;
}

#endif

// SAXParser and related parsing.

#include <Poseidon/Network/XML/Xml.hpp>

typedef QIStream Stream;

int XMLAttributes::Add(RString name, RString value)
{
    int index = AutoArray<XMLAttribute>::Add();
    XMLAttribute& attribute = Set(index);
    attribute.name = name;
    attribute.value = value;
    return index;
}

const XMLAttribute* XMLAttributes::Find(RString name) const
{
    for (int i = 0; i < Size(); i++)
    {
        if (Get(i).name == name)
        {
            return &Get(i);
        }
    }
    return nullptr;
}

#if POSEIDON_USE_RUST

bool SAXParser::Parse(QIStream& in)
{
    _abort = false;
    OnStartDocument();

    while (!_abort)
    {
        I_AM_ALIVE();

        Poseidon::Rust::Reply reply;
        const int32_t result = prs_xml_next(Poseidon::Rust::Stream(in), Poseidon::Rust::Reply::Write, &reply);
        if (result == PRS_XML_END)
        {
            OnEndDocument();
            return true;
        }
        if (result == PRS_XML_FAILED)
        {
            return false;
        }
        for (uint32_t events = reply.Count(); events > 0; events--)
        {
            const int32_t event = reply.Int();
            const RString text = reply.Text().c_str();
            if (event == PRS_XML_START_ELEMENT)
            {
                XMLAttributes attributes;
                for (uint32_t left = reply.Count(); left > 0; left--)
                {
                    const RString name = reply.Text().c_str();
                    const RString value = reply.Text().c_str();
                    attributes.Add(name, value);
                }
                OnStartElement(text, attributes);
            }
            else if (event == PRS_XML_END_ELEMENT)
            {
                OnEndElement(text);
            }
            else
            {
                OnCharacters(text);
            }
        }
    }
    return true;
}

#else

#define ISSPACE(c) ((c) >= 0 && (c) <= 32)

static void SkipSpaces(Stream& in)
{
    int c = in.get();
    while (!in.eof() && !in.fail() && ISSPACE(c))
    {
        c = in.get();
    }
    if (!in.eof() && !in.fail())
    {
        in.unget();
    }
}

static char ReadChar(Stream& in)
{
    char buf[256];
    int len = 0;
    int c = in.get();
    while (!in.eof() && !in.fail() && c != ';')
    {
        if (len < static_cast<int>(sizeof(buf)) - 1)
        {
            buf[len++] = c;
        }
        c = in.get();
    }
    buf[len] = 0;

    if (buf[0] == '#')
    {
        return atoi(buf + 1);
    }
    else if (stricmp(buf, "amp") == 0)
    {
        return '&';
    }
    else if (stricmp(buf, "apos") == 0)
    {
        return '\'';
    }
    else if (stricmp(buf, "quot") == 0)
    {
        return '\"';
    }
    else if (stricmp(buf, "lt") == 0)
    {
        return '<';
    }
    else if (stricmp(buf, "gt") == 0)
    {
        return '>';
    }
    return '?'; // unknown
}

static RString ReadPropertyName(Stream& in)
{
    char buf[256];
    int len = 0;
    int c = in.get();
    while (!in.eof() && !in.fail() && !ISSPACE(c) && c != '=')
    {
        if (len < static_cast<int>(sizeof(buf)) - 1)
        {
            buf[len++] = c;
        }
        c = in.get();
    }
    if (!in.eof() && !in.fail())
    {
        in.unget();
    }
    buf[len] = 0;
    return buf;
}

static RString ReadPropertyValue(Stream& in)
{
    SkipSpaces(in);
    int c = in.get();
    if (c != '=')
    {
        in.unget();
        return "";
    }

    SkipSpaces(in);
    c = in.get();
    if (c != '"' && c != '\'')
    {
        in.unget();
        return "";
    }

    int term = c;

    char buf[256];
    int len = 0;
    c = in.get();
    if (c == '&')
    {
        c = ReadChar(in);
    }
    while (!in.eof() && !in.fail() && c != term)
    {
        if (len < static_cast<int>(sizeof(buf)) - 1)
        {
            buf[len++] = c;
        }
        c = in.get();
        if (c == '&')
        {
            c = ReadChar(in);
        }
    }
    buf[len] = 0;
    return buf;
}

static RString ReadTag(Stream& in)
{
    char buf[256];
    int len = 0;
    int c = in.get();
    while (!in.eof() && !in.fail() && isalnum(c))
    {
        if (len < static_cast<int>(sizeof(buf)) - 1)
        {
            buf[len++] = c;
        }
        c = in.get();
    }
    if (!in.eof() && !in.fail())
    {
        in.unget();
    }
    buf[len] = 0;
    return buf;
}

static void SkipTag(Stream& in)
{
    int c = in.get();
    while (!in.eof() && !in.fail() && c != '>')
    {
        c = in.get();
    }
}

static RString ReadText(Stream& in)
{
    SkipSpaces(in);

    char buf[2048];
    int len = 0;
    int c = in.get();
    while (!in.eof() && !in.fail() && c != '<')
    {
        if (c == 0x0a)
        {
            // avoid spaces at line end
            while (len > 0 && buf[len - 1] == ' ')
            {
                len--;
            }
            // avoid CR LF at begin of the text
            if (len == 0)
            {
                goto ReadTextContinue;
            }
        }
        if (c != 0x0d) // avoid CR LF -> 2 spaces (CRLF and LF are handled well)
        {
            if (ISSPACE(c))
            {
                c = ' ';
            }
            else if (c == '&')
            {
                c = ReadChar(in);
            }
            if (len < static_cast<int>(sizeof(buf)) - 1)
            {
                buf[len++] = c;
            }
        }
    ReadTextContinue:
        c = in.get();
    }
    if (!in.eof() && !in.fail())
    {
        in.unget();
    }
    // RTRIM
    while (len > 0 && ISSPACE(buf[len - 1]))
    {
        len--;
    }
    buf[len] = 0;
    return buf;
}

bool SAXParser::Parse(QIStream& in)
{
    _abort = false;
    OnStartDocument();

    int c;
    while (!_abort)
    {
        I_AM_ALIVE();

        c = in.get();
        if (in.eof())
        {
            OnEndDocument();
            return true;
        }
        if (in.fail())
        {
            return false;
        }

        if (c == '<')
        {
            c = in.get();
            if (c == '/')
            {
                RString tag = ReadTag(in);
                OnEndElement(tag);
            }
            else if (isalnum(c))
            {
                in.unget();
                RString tag = ReadTag(in);

                // check for attributes
                XMLAttributes attributes;
                SkipSpaces(in);
                c = in.get();
                in.unget();
                while (c != '>' && c != '/')
                {
                    RString name = ReadPropertyName(in);
                    if (name.GetLength() == 0)
                    {
                        return false;
                    }
                    RString value = ReadPropertyValue(in);
                    attributes.Add(name, value);
                    SkipSpaces(in);
                    c = in.get();
                    in.unget();
                }
                OnStartElement(tag, attributes);
                if (c == '/')
                {
                    OnEndElement(tag);
                    in.get();
                    c = in.get();
                    in.unget();
                }
            }
            SkipTag(in);
        }
        else
        {
            // text
            in.unget();
            RString text = ReadText(in);
            if (text.GetLength() > 0)
            {
                OnCharacters(text);
            }
        }
    }
    return true;
}

#endif // POSEIDON_USE_RUST
