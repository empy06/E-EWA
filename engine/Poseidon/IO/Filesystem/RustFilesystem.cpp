#if POSEIDON_USE_RUST

// FileOps, DirScanner, DirTree and most of Utf8Paths, with one version for all systems.

#include <Poseidon/IO/Filesystem/DirScanner.hpp>
#include <Poseidon/IO/Filesystem/DirTree.hpp>
#include <Poseidon/IO/Filesystem/FileOps.hpp>
#include <Poseidon/IO/Filesystem/Utf8Paths.hpp>

#include <PoseidonRs/Bridge.hpp>

namespace Poseidon
{

HANDLE OpenFileForRead(const char* path)
{
    return (HANDLE)prs_fs_open(path, 'r');
}

HANDLE OpenFileForWrite(const char* path, bool truncate)
{
    return (HANDLE)prs_fs_open(path, truncate ? 'w' : '+');
}

HANDLE OpenFileForAppend(const char* path)
{
    return (HANDLE)prs_fs_open(path, 'a');
}

int GetOpenFileSize(HANDLE f)
{
    return prs_fs_open_file_size((intptr_t)f);
}

bool FilePathExists(const char* path)
{
    return prs_fs_exists(path);
}

bool ResolveFilePath(const char* path, char* out, size_t outLen)
{
    std::string resolved;
    if (outLen == 0 || !prs_fs_resolve(path, Rust::Append<std::string>, &resolved))
    {
        return false;
    }
    snprintf(out, outLen, "%s", resolved.c_str());
    return true;
}

DirScanner::DirScanner() = default;
DirScanner::~DirScanner() = default;

bool DirScanner::First(const char* dir, const char* ext)
{
    Close();
    Rust::Reply reply;
    prs_fs_scan(dir, ext, Rust::Reply::Write, &reply);
    _entries.resize(reply.Count());
    for (Entry& entry : _entries)
    {
        entry.name = reply.Text();
        entry.isDirectory = reply.Count() != 0;
    }
    return !_entries.empty();
}

bool DirScanner::Next()
{
    if (_current < _entries.size())
    {
        _current++;
    }
    return _current < _entries.size();
}

void DirScanner::Close()
{
    _entries.clear();
    _current = 0;
}

const char* DirScanner::GetName() const
{
    return _current < _entries.size() ? _entries[_current].name.c_str() : "";
}

bool DirScanner::IsDirectory() const
{
    return _current < _entries.size() && _entries[_current].isDirectory;
}

void DeleteDirectoryStructure(const char* name, bool deleteDir)
{
    prs_fs_delete_tree(name, deleteDir);
}

std::vector<DirectoryEntryUtf8> ListDirectoryEntriesUtf8(const char* dir)
{
    Rust::Reply reply;
    prs_fs_list(dir, Rust::Reply::Write, &reply);
    std::vector<DirectoryEntryUtf8> entries(reply.Count());
    for (DirectoryEntryUtf8& entry : entries)
    {
        entry.name = reply.Text();
        entry.size = reply.Get<std::uint64_t>();
        entry.isDirectory = reply.Count() != 0;
    }
    return entries;
}

bool CopyFileUtf8(const char* src, const char* dst, bool failIfExists)
{
    return prs_fs_copy(src, dst, failIfExists);
}

bool RepairMissingFilePermissionsUtf8(const char* path)
{
    return prs_fs_repair_permissions(path);
}

bool CreateDirectoryUtf8(const char* path)
{
    return prs_fs_create_dir(path);
}

bool FileExistsUtf8(const char* path)
{
    return prs_fs_is_file(path);
}

std::vector<char> ReadFileUtf8(const char* path)
{
    std::vector<char> data;
    prs_fs_read(path, Rust::Append<std::vector<char>>, &data);
    return data;
}

bool WriteFileUtf8(const char* path, const void* data, std::size_t size)
{
    return (data != nullptr || size == 0) && prs_fs_write(path, Rust::Bytes(data), size);
}

} // namespace Poseidon

#endif
