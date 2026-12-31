#pragma once

// An OpenGL that draws nothing, for the ops in this folder. It writes every call with its
// arguments into the dump, uploaded data as a hash, and answers queries from what has been set.
// SDL's functions for a context are replaced too (see CMakeLists.txt), so no screen is needed.

#include "../Oracle.hpp"

#include <deque>
#include <map>
#include <vector>

namespace Oracle
{
struct FakeGL
{
    Dump* out = nullptr;

    // What a script may change.
    std::deque<unsigned> errors; // returned by glGetError, one after the other
    std::string vendorExtension; // one more extension
    int memoryInfo[4] = {};      // of vendorExtension, in KB
    int maxSamples = 8;
    float maxAnisotropy = 16;
    int binarySize = 64;       // of a linked program; 0 if the driver cannot return it
    int failShaderIn = 0;      // this many compilations from now, one fails
    int failLinkIn = 0;        // counts loaded binaries too
    int failMapIn = 0;         // glMapBuffer and glMapBufferRange
    int failFramebufferIn = 0; // glCheckFramebufferStatus
    unsigned contextFlags = 2; // debug
    // For textures.
    int failTextureIn = 0;       // this many calls of glGenTextures from now, one gives 0
    int failTextures = 0;        // and so many after it
    bool hideExtensions = false; // says there are none
    int failBinaryIn = 0;        // glGetProgramBinary, which then writes nothing
    std::string missingName;     // of a uniform or a block that no program has

    // For buffers, render targets and shadow maps.
    bool context = true; // whether there is an OpenGL at all

    // For drawing.
    unsigned missingExtensions = 0; // so many of the first ones are not there: clip control, debug groups

    // Writes something that is not an OpenGL call.
    void Note(const char* what, int64_t value) { out->Int(what, value); }

    static FakeGL& Get();
    // With GL33_REAL in the environment, the calls go to the OpenGL of this computer, which Mesa draws
    // without a screen. The dump has the pictures then instead of the calls.
    static bool IsReal();
};
} // namespace Oracle
