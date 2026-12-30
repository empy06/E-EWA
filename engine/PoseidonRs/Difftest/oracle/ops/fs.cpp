#include "Oracle.hpp"

#include <Poseidon/Foundation/platform.hpp>
#include <Poseidon/IO/Filesystem/DirScanner.hpp>
#include <Poseidon/IO/Filesystem/DirTree.hpp>
#include <Poseidon/IO/Filesystem/FileOps.hpp>
#include <Poseidon/IO/Filesystem/Utf8Paths.hpp>

#include <algorithm>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <vector>

using namespace Poseidon;
namespace fs = std::filesystem;

static std::vector<std::string> Split(const std::string& text, char separator)
{
    std::vector<std::string> parts;
    size_t start = 0;
    while (start <= text.size())
    {
        const size_t end = std::min(text.find(separator, start), text.size());
        parts.push_back(text.substr(start, end - start));
        start = end + 1;
    }
    return parts;
}

static std::string Contents(const std::string& path)
{
    std::ifstream file(path, std::ios::binary);
    return std::string(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
}

// Input: paths, one per line. Nothing is read from disk.
ORACLE_OP(path)
{
    for (const std::string& line : Split(in.data, '\n'))
    {
        LocalPath(local, line.c_str());
        out.Text("local", local);
        out.Text("native", platformPath(line));
        const fs::path path = FilesystemPathFromUtf8(line);
        out.Text("bytes", FilesystemPathToUtf8(path));
        out.Text("parent", FilesystemPathToUtf8(path.parent_path()));
        out.Text("name", FilesystemPathToUtf8(path.filename()));
    }
}

static void DumpHandle(HANDLE file, Oracle::Dump& out)
{
    out.Int("open", file != INVALID_HANDLE_VALUE);
    if (file == INVALID_HANDLE_VALUE)
    {
        return;
    }
    out.Int("size", GetOpenFileSize(file));
    char data[4096];
    const ssize_t size = ::read(file, data, sizeof(data));
    out.Int("read", size >= 0);
    out.Blob("data", data, std::max<ssize_t>(size, 0));
    ::close(file);
}

static void Scan(const char* dir, const char* extension, Oracle::Dump& out)
{
    DirScanner scanner;
    for (bool found = scanner.First(dir, extension); found; found = scanner.Next())
    {
        out.Text("name", scanner.GetName());
        out.Int("folder", scanner.IsDirectory());
    }
    out.Int("end", 0);
}

// Input: a random number. The Rust side has made <input>.d and <input>.paths from it.
ORACLE_OP(fs_names)
{
    const std::vector<std::string> paths = Split(Contents(in.path + ".paths"), '\n');
    fs::current_path(in.path + ".d");
    for (const std::string& line : paths)
    {
        const char* path = line.c_str();
        out.Text("path", line);
        out.Int("exists", FilePathExists(path));
        char resolved[MaxFileName] = "";
        const bool isResolved = ResolveFilePath(path, resolved, sizeof(resolved));
        out.Text("resolved", isResolved ? resolved : "none");
        DumpHandle(OpenFileForRead(path), out);
        for (const char* extension : {(const char*)nullptr, "", ".pbo", "XT", ".a_long_extension"})
        {
            Scan(path, extension, out);
        }
        for (const DirectoryEntryUtf8& entry : ListDirectoryEntriesUtf8(path))
        {
            out.Text("entry", entry.name);
            out.Int("size", static_cast<int64_t>(entry.size));
            out.Int("folder", entry.isDirectory);
        }
        out.Int("file", FileExistsUtf8(path));
        // It throws for a folder: the size of one is reported as 2^63 - 1.
        std::error_code error;
        const std::vector<char> data = fs::is_directory(path, error) ? std::vector<char>() : ReadFileUtf8(path);
        out.Blob("contents", data.data(), data.size());
    }
}

static void DumpTree(const fs::path& dir, Oracle::Dump& out)
{
    std::vector<fs::path> paths;
    for (const auto& entry : fs::directory_iterator(dir))
    {
        paths.push_back(entry.path());
    }
    std::sort(paths.begin(), paths.end(),
              [](const fs::path& a, const fs::path& b) { return a.native() < b.native(); });
    for (const fs::path& path : paths)
    {
        const fs::file_status status = fs::symlink_status(path);
        out.Text("path", path.string());
        out.Int("mode", static_cast<int64_t>(status.permissions()));
        if (fs::is_symlink(status))
        {
            out.Text("link", fs::read_symlink(path).string());
        }
        else if (fs::is_directory(status))
        {
            DumpTree(path, out);
        }
        else
        {
            const std::string data = Contents(path);
            out.Blob("data", data.data(), data.size());
        }
    }
}

static bool WriteAndClose(HANDLE file)
{
    if (file == INVALID_HANDLE_VALUE)
    {
        return false;
    }
    const bool ok = ::write(file, "new", 3) == 3;
    ::close(file);
    return ok;
}

// Stop unless the path is inside the root, symbolic links included. A second line of defence
// for the actions that delete and write.
static void AssertInside(const fs::path& root, const std::string& name)
{
    for (const std::string& text : {name, platformPath(name)})
    {
        fs::path part = root / text; // an absolute name replaces the root
        std::error_code error;
        fs::path real = fs::canonical(part, error);
        while (error && part.has_relative_path())
        {
            part = part.parent_path();
            real = fs::canonical(part, error);
        }
        const auto end = std::mismatch(root.begin(), root.end(), real.begin(), real.end()).first;
        if (error || end != root.end())
        {
            abort();
        }
    }
}

static bool Change(const std::string& what, const char* a, const char* b)
{
    if (what == "create")
        return CreateDirectoryUtf8(a);
    if (what == "write")
        return WriteFileUtf8(a, "written", 7);
    if (what == "copy")
        return CopyFileUtf8(a, b, false);
    if (what == "copy new")
        return CopyFileUtf8(a, b, true);
    if (what == "repair")
        return RepairMissingFilePermissionsUtf8(a);
    if (what == "open")
        return WriteAndClose(OpenFileForWrite(a, true));
    if (what == "open old")
        return WriteAndClose(OpenFileForWrite(a, false));
    if (what == "append")
        return WriteAndClose(OpenFileForAppend(a));
    DeleteDirectoryStructure(a, what == "delete");
    return false;
}

// Input: a random number. The Rust side has made <input>.1.d and <input>.actions from it, and
// <input>.2.d for itself. Every line of the second is an action and two paths.
ORACLE_OP(fs_change)
{
    const std::vector<std::string> actions = Split(Contents(in.path + ".actions"), '\n');
    const fs::path root = fs::canonical(in.path + ".1.d");
    fs::current_path(root);
    for (const std::string& line : actions)
    {
        const std::vector<std::string> action = Split(line, '\t');
        AssertInside(root, action[1]);
        AssertInside(root, action[2]);
        out.Text("action", line);
        out.Int("result", Change(action[0], action[1].c_str(), action[2].c_str()));
        if (!fs::exists(root))
        {
            out.Int("root deleted", 1);
            return;
        }
        DumpTree(".", out);
    }
}
