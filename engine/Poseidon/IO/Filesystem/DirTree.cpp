#if !POSEIDON_USE_RUST // see RustFilesystem.cpp
#include <Poseidon/IO/Filesystem/DirTree.hpp>

#include <Poseidon/Foundation/platform.hpp>

#include <stdio.h>
#include <string.h>
#ifndef _WIN32
#include <unistd.h>
#endif
#ifdef _WIN32
#include <windows.h>
#include <io.h>
#include <direct.h>
#endif
#include <sys/stat.h>

namespace Poseidon
{

namespace
{
// If the path is a link, delete the link but not what it leads to. Returns false if it is not one.
bool DeleteLink(const char* path)
{
#ifdef _WIN32
    WIN32_FIND_DATAA info;
    HANDLE found = ::FindFirstFileA(path, &info);
    if (found == INVALID_HANDLE_VALUE)
    {
        return false;
    }
    ::FindClose(found);
    // Symbolic links and junctions, but not the online-only files of OneDrive and the like.
    if ((info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) == 0 || !IsReparseTagNameSurrogate(info.dwReserved0))
    {
        return false;
    }
    if ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0)
    {
        ::RemoveDirectoryA(path);
    }
    else
    {
        ::DeleteFileA(path);
    }
#else
    struct stat info;
    if (lstat(path, &info) != 0 || !S_ISLNK(info.st_mode))
    {
        return false;
    }
    unlink(path);
#endif
    return true;
}
} // namespace

void DeleteDirectoryStructure(const char* name, bool deleteDir)
{
    if (!name || *name == 0)
    {
        return;
    }

    // Normalize to the platform separator up front. _findfirst tolerates either
    // separator, but the raw chmod/unlink/rmdir below are separator-sensitive:
    // callers pass mission/campaign paths built with backslashes, so on Linux
    // an un-normalized path would make every delete a literal-filename no-op.
    char base[MaxFileName];
    snprintf(base, sizeof(base), "%s", name);
    platformPath(base);

    char buffer[MaxFileName];
    snprintf(buffer, sizeof(buffer), "%s%c*.*", base, PATH_SEP);

    _finddata_t info;
    intptr_t h = _findfirst(buffer, &info);
    if (h != -1)
    {
        do
        {
            if (strcmp(info.name, ".") == 0 || strcmp(info.name, "..") == 0)
            {
                continue;
            }
            snprintf(buffer, sizeof(buffer), "%s%c%s", base, PATH_SEP, info.name);
            if (DeleteLink(buffer))
            {
                continue;
            }
            if ((info.attrib & _A_SUBDIR) != 0)
            {
                DeleteDirectoryStructure(buffer, true);
            }
            else
            {
                chmod(buffer, _S_IREAD | _S_IWRITE);
                unlink(buffer);
            }
        } while (_findnext(h, &info) == 0);
        _findclose(h);
    }
    if (deleteDir)
    {
        chmod(base, _S_IREAD | _S_IWRITE);
        rmdir(base);
    }
}

} // namespace Poseidon
#endif
