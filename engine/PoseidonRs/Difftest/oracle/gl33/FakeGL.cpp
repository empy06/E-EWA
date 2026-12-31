#include "FakeGL.hpp"

#include <Poseidon/Graphics/Shared/PNGWriter.hpp>

#include <SDL3/SDL.h>
#include <glad/gl.h>

#include <algorithm>
#include <cstdlib>
#include <cstring>
#include <set>
#include <unistd.h>

using Oracle::FakeGL;

FakeGL& FakeGL::Get()
{
    static FakeGL fake;
    return fake;
}

namespace
{
FakeGL& Fake()
{
    return FakeGL::Get();
}

// What the calls so far have set.
struct State
{
    std::map<GLenum, GLuint> last;              // number given last, for each kind of object
    std::map<GLenum, std::set<GLuint>> deleted; // to be given again, as drivers do
    std::map<GLenum, GLuint> buffers;           // bound, for each target
    std::map<GLuint, size_t> sizes;             // of buffers
    std::map<GLenum, std::vector<uint8_t>> mapped;
    std::map<GLuint, bool> compiled, linked;
    std::map<std::pair<GLuint, std::string>, int> locations;
    std::map<std::pair<int, GLenum>, GLuint> textures; // bound, for each unit and target
    int unit = 0;
    GLuint vao = 0, program = 0, drawFramebuffer = 0, readFramebuffer = 0;
    GLint viewport[4] = {0, 0, 640, 480};
    int alignment = 4, rowLength = 0;
    std::map<GLuint, size_t> layered; // pixels of texture arrays
} state;

struct Arguments
{
    std::string text;

    void Add(const std::string& value)
    {
        if (!text.empty())
            text += ' ';
        text += value;
    }
    void operator()(float value)
    {
        uint32_t bits;
        memcpy(&bits, &value, sizeof(bits));
        char hex[16];
        snprintf(hex, sizeof(hex), "%08x", bits);
        Add(hex);
    }
    void operator()(double value) { (*this)(static_cast<float>(value)); }
    void operator()(const std::string& value) { Add(value); }
    // Offsets into buffers.
    void operator()(const void* value) { Add(std::to_string(reinterpret_cast<intptr_t>(value))); }
    template <class T>
    void operator()(T value)
    {
        Add(std::to_string(static_cast<int64_t>(value)));
    }
};

template <class... T>
void Record(const char* name, T... values)
{
    Arguments arguments;
    (arguments(values), ...);
    Fake().out->Text(name, arguments.text);
}

std::string Hash(const void* data, size_t size)
{
    if (!data)
        return "null";
    uint64_t hash = 0xcbf29ce484222325;
    size_t start = 0;
    // Large textures take too long byte by byte.
    for (; size > 0x10000 && start + 8 <= size; start += 8)
    {
        uint64_t word;
        memcpy(&word, static_cast<const uint8_t*>(data) + start, 8);
        hash = (hash ^ word) * 0x100000001b3;
        hash ^= hash >> 32;
    }
    for (size_t i = start; i < size; i++)
        hash = (hash ^ static_cast<const uint8_t*>(data)[i]) * 0x100000001b3;
    char text[40];
    snprintf(text, sizeof(text), "%zu:%016llx", size, static_cast<unsigned long long>(hash));
    // To see what differs.
    static const bool whole = getenv("GL33_WHOLE_DATA") != nullptr;
    if (!whole)
        return text;
    std::string words = text;
    for (size_t i = 0; i < size; i += 4)
    {
        uint32_t word = 0;
        memcpy(&word, static_cast<const uint8_t*>(data) + i, std::min<size_t>(4, size - i));
        snprintf(text, sizeof(text), " %08x", word);
        words += text;
    }
    return words;
}

bool FailsNow(int& in)
{
    return in > 0 && --in == 0;
}

bool TextureFailsNow()
{
    if (!FailsNow(Fake().failTextureIn))
        return false;
    if (Fake().failTextures > 0)
    {
        Fake().failTextures--;
        Fake().failTextureIn = 1;
    }
    return true;
}

size_t PixelSize(GLenum format, GLenum type)
{
    switch (type)
    {
        case GL_UNSIGNED_SHORT_5_6_5:
        case GL_UNSIGNED_SHORT_1_5_5_5_REV:
        case GL_UNSIGNED_SHORT_4_4_4_4_REV:
            return 2;
        case GL_UNSIGNED_INT_8_8_8_8_REV:
        case GL_FLOAT: // depth only
            return 4;
    }
    switch (format)
    {
        case GL_RED:
            return 1;
        case GL_RG:
            return 2;
        case GL_RGB:
            return 3;
    }
    return 4;
}

// The pixels that OpenGL reads: all rows, without the space between them.
std::string Pixels(const void* data, int width, int height, GLenum format, GLenum type)
{
    if (!data)
        return "null";
    const size_t pixel = PixelSize(format, type);
    const size_t length = state.rowLength > 0 ? state.rowLength : width;
    const size_t align = state.alignment;
    const size_t pitch = (length * pixel + align - 1) / align * align;
    std::string used;
    for (int y = 0; y < height; y++)
        used.append(static_cast<const char*>(data) + y * pitch, width * pixel);
    return Hash(used.data(), used.size());
}

GLuint NewId(GLenum kind)
{
    std::set<GLuint>& deleted = state.deleted[kind];
    if (deleted.empty())
        return ++state.last[kind];
    return deleted.extract(deleted.begin()).value();
}

// What is deleted is not bound any more.
void Forget(GLenum kind, GLuint id)
{
    if (id == 0)
        return;
    state.deleted[kind].insert(id);
    const auto unbind = [id](GLuint& bound) { bound = bound == id ? 0 : bound; };
    switch (kind)
    {
        case 'B':
            for (auto& [target, bound] : state.buffers)
                unbind(bound);
            break;
        case 'F':
            unbind(state.drawFramebuffer);
            unbind(state.readFramebuffer);
            break;
        case 'T':
            for (auto& [where, bound] : state.textures)
                unbind(bound);
            break;
        case 'V':
            unbind(state.vao);
            break;
    }
}

void Generate(const char* name, GLenum kind, GLsizei count, GLuint* ids)
{
    Record(name, count);
    for (GLsizei i = 0; i < count; i++)
        ids[i] = kind == 'T' && TextureFailsNow() ? 0 : NewId(kind);
}

void Delete(const char* name, GLenum kind, GLsizei count, const GLuint* ids)
{
    Arguments list;
    for (GLsizei i = 0; i < count; i++)
    {
        list(ids[i]);
        Forget(kind, ids[i]);
    }
    Record(name, list.text);
}

void Fill(void* pixels, size_t size)
{
    for (size_t i = 0; i < size; i++)
        static_cast<uint8_t*>(pixels)[i] = static_cast<uint8_t>(i * 37 + state.last['r']);
    state.last['r'] += 11;
}

// Functions that only get recorded.
#define PLAIN(name, parameters, ...)     \
    void Fake##name parameters           \
    {                                    \
        Record("gl" #name, __VA_ARGS__); \
    }

PLAIN(AttachShader, (GLuint program, GLuint shader), program, shader)
PLAIN(BindBufferBase, (GLenum target, GLuint index, GLuint buffer), target, index, buffer)
PLAIN(BindRenderbuffer, (GLenum target, GLuint id), target, id)
PLAIN(BindSampler, (GLuint unit, GLuint id), unit, id)
PLAIN(BlendFunc, (GLenum s, GLenum d), s, d)
PLAIN(BlendFuncSeparate, (GLenum s, GLenum d, GLenum sa, GLenum da), s, d, sa, da)
PLAIN(BlitFramebuffer,
      (GLint x, GLint y, GLint x1, GLint y1, GLint dx, GLint dy, GLint dx1, GLint dy1, GLbitfield mask, GLenum filter),
      x, y, x1, y1, dx, dy, dx1, dy1, mask, filter)
PLAIN(Clear, (GLbitfield mask), mask)
PLAIN(ClearColor, (GLfloat r, GLfloat g, GLfloat b, GLfloat a), r, g, b, a)
PLAIN(ClearDepth, (GLdouble depth), depth)
PLAIN(ClipControl, (GLenum origin, GLenum depth), origin, depth)
PLAIN(ColorMask, (GLboolean r, GLboolean g, GLboolean b, GLboolean a), r, g, b, a)
PLAIN(CopyTexSubImage2D,
      (GLenum target, GLint level, GLint tx, GLint ty, GLint x, GLint y, GLsizei width, GLsizei height), target, level,
      tx, ty, x, y, width, height)
PLAIN(CullFace, (GLenum mode), mode)
PLAIN(DebugMessageControl,
      (GLenum source, GLenum type, GLenum severity, GLsizei count, const GLuint*, GLboolean enabled), source, type,
      severity, count, enabled)
PLAIN(DepthFunc, (GLenum func), func)
PLAIN(DepthMask, (GLboolean flag), flag)
PLAIN(Disable, (GLenum what), what)
PLAIN(DrawArrays, (GLenum mode, GLint first, GLsizei count), mode, first, count)
PLAIN(DrawBuffer, (GLenum buffer), buffer)
PLAIN(DrawElements, (GLenum mode, GLsizei count, GLenum type, const void* offset), mode, count, type, offset)
PLAIN(DrawElementsInstanced, (GLenum mode, GLsizei count, GLenum type, const void* offset, GLsizei instances), mode,
      count, type, offset, instances)
PLAIN(Enable, (GLenum what), what)
PLAIN(EnableVertexAttribArray, (GLuint index), index)
PLAIN(FramebufferRenderbuffer, (GLenum target, GLenum attachment, GLenum kind, GLuint id), target, attachment, kind, id)
PLAIN(FramebufferTexture2D, (GLenum target, GLenum attachment, GLenum kind, GLuint id, GLint level), target, attachment,
      kind, id, level)
PLAIN(FramebufferTextureLayer, (GLenum target, GLenum attachment, GLuint id, GLint level, GLint layer), target,
      attachment, id, level, layer)
PLAIN(FrontFace, (GLenum mode), mode)
PLAIN(GenerateMipmap, (GLenum target), target)
PLAIN(PolygonOffset, (GLfloat factor, GLfloat units), factor, units)
PLAIN(ProgramParameteri, (GLuint program, GLenum what, GLint value), program, what, value)
PLAIN(ReadBuffer, (GLenum buffer), buffer)
PLAIN(RenderbufferStorage, (GLenum target, GLenum format, GLsizei width, GLsizei height), target, format, width, height)
PLAIN(RenderbufferStorageMultisample, (GLenum target, GLsizei samples, GLenum format, GLsizei width, GLsizei height),
      target, samples, format, width, height)
PLAIN(SamplerParameterf, (GLuint id, GLenum what, GLfloat value), id, what, value)
PLAIN(SamplerParameteri, (GLuint id, GLenum what, GLint value), id, what, value)
PLAIN(Scissor, (GLint x, GLint y, GLsizei width, GLsizei height), x, y, width, height)
PLAIN(StencilFunc, (GLenum func, GLint value, GLuint mask), func, value, mask)
PLAIN(StencilOp, (GLenum fail, GLenum zfail, GLenum zpass), fail, zfail, zpass)
PLAIN(TexParameterf, (GLenum target, GLenum what, GLfloat value), target, what, value)
PLAIN(TexParameteri, (GLenum target, GLenum what, GLint value), target, what, value)
PLAIN(TexStorage2D, (GLenum target, GLsizei levels, GLenum format, GLsizei width, GLsizei height), target, levels,
      format, width, height)
PLAIN(Uniform1f, (GLint location, GLfloat value), location, value)
PLAIN(Uniform1i, (GLint location, GLint value), location, value)
PLAIN(UniformBlockBinding, (GLuint program, GLuint block, GLuint binding), program, block, binding)
PLAIN(UniformMatrix4fv, (GLint location, GLsizei count, GLboolean transpose, const GLfloat* values), location, count,
      transpose, Hash(values, count * 64))
PLAIN(VertexAttribPointer,
      (GLuint index, GLint size, GLenum type, GLboolean normalized, GLsizei stride, const void* offset), index, size,
      type, normalized, stride, offset)
PLAIN(PushDebugGroup, (GLenum source, GLuint id, GLsizei length, const GLchar* text), source, id,
      length < 0 ? std::string(text) : std::string(text, length))
PLAIN(CompressedTexSubImage2D,
      (GLenum target, GLint level, GLint x, GLint y, GLsizei width, GLsizei height, GLenum format, GLsizei size,
       const void* data),
      target, level, x, y, width, height, format, Hash(data, size))

#define WITHOUT_ARGUMENTS(name) \
    void Fake##name()           \
    {                           \
        Record("gl" #name);     \
    }

WITHOUT_ARGUMENTS(Flush)
WITHOUT_ARGUMENTS(PopDebugGroup)

#define OBJECTS(name)                                       \
    void FakeGen##name(GLsizei count, GLuint* ids)          \
    {                                                       \
        Generate("glGen" #name, #name[0], count, ids);      \
    }                                                       \
    void FakeDelete##name(GLsizei count, const GLuint* ids) \
    {                                                       \
        Delete("glDelete" #name, #name[0], count, ids);     \
    }

OBJECTS(Buffers)
OBJECTS(Framebuffers)
OBJECTS(Renderbuffers)
OBJECTS(Samplers)
OBJECTS(Textures)
OBJECTS(VertexArrays)

void FakeActiveTexture(GLenum unit)
{
    Record("glActiveTexture", unit - GL_TEXTURE0);
    state.unit = static_cast<int>(unit - GL_TEXTURE0);
}

void FakeBindBuffer(GLenum target, GLuint id)
{
    Record("glBindBuffer", target, id);
    state.buffers[target] = id;
}

void FakeBindFramebuffer(GLenum target, GLuint id)
{
    Record("glBindFramebuffer", target, id);
    if (target != GL_READ_FRAMEBUFFER)
        state.drawFramebuffer = id;
    if (target != GL_DRAW_FRAMEBUFFER)
        state.readFramebuffer = id;
}

void FakeBindTexture(GLenum target, GLuint id)
{
    Record("glBindTexture", target, id);
    state.textures[{state.unit, target}] = id;
}

void FakeBindVertexArray(GLuint id)
{
    Record("glBindVertexArray", id);
    state.vao = id;
}

void FakeBufferData(GLenum target, GLsizeiptr size, const void* data, GLenum usage)
{
    Record("glBufferData", target, size, Hash(data, size), usage);
    state.sizes[state.buffers[target]] = size;
}

void FakeBufferSubData(GLenum target, GLintptr offset, GLsizeiptr size, const void* data)
{
    Record("glBufferSubData", target, offset, Hash(data, size));
}

void* Map(const char* name, GLenum target, GLintptr offset, GLsizeiptr size, GLbitfield access)
{
    Record(name, target, offset, size, access);
    if (FailsNow(Fake().failMapIn))
        return nullptr;
    auto& memory = state.mapped[target];
    memory.assign(size + 1, 0xcd);
    return memory.data();
}

void* FakeMapBuffer(GLenum target, GLenum access)
{
    return Map("glMapBuffer", target, 0, state.sizes[state.buffers[target]], access);
}

void* FakeMapBufferRange(GLenum target, GLintptr offset, GLsizeiptr size, GLbitfield access)
{
    return Map("glMapBufferRange", target, offset, size, access);
}

GLboolean FakeUnmapBuffer(GLenum target)
{
    auto& memory = state.mapped[target];
    Record("glUnmapBuffer", target, Hash(memory.data(), memory.size()));
    memory.clear();
    return GL_TRUE;
}

GLenum FakeCheckFramebufferStatus(GLenum target)
{
    Record("glCheckFramebufferStatus", target);
    return FailsNow(Fake().failFramebufferIn) ? GL_FRAMEBUFFER_UNSUPPORTED : GL_FRAMEBUFFER_COMPLETE;
}

GLuint FakeCreateShader(GLenum type)
{
    Record("glCreateShader", type);
    return NewId('P');
}

GLuint FakeCreateProgram()
{
    Record("glCreateProgram");
    return NewId('P');
}

void FakeDeleteProgram(GLuint program)
{
    Record("glDeleteProgram", program);
    // One in use stays until another one is.
    if (program != state.program)
        Forget('P', program);
}

void FakeDeleteShader(GLuint shader)
{
    Record("glDeleteShader", shader);
    Forget('P', shader);
}

void FakeShaderSource(GLuint shader, GLsizei count, const GLchar* const* texts, const GLint* lengths)
{
    std::string text;
    for (GLsizei i = 0; i < count; i++)
        text += lengths && lengths[i] >= 0 ? std::string(texts[i], lengths[i]) : std::string(texts[i]);
    Record("glShaderSource", shader, Hash(text.data(), text.size()));
}

void FakeCompileShader(GLuint shader)
{
    Record("glCompileShader", shader);
    state.compiled[shader] = !FailsNow(Fake().failShaderIn);
}

void FakeLinkProgram(GLuint program)
{
    Record("glLinkProgram", program);
    state.linked[program] = !FailsNow(Fake().failLinkIn);
}

void FakeProgramBinary(GLuint program, GLenum format, const void* data, GLsizei size)
{
    Record("glProgramBinary", program, format, Hash(data, size));
    state.linked[program] = !FailsNow(Fake().failLinkIn);
}

void FakeGetProgramBinary(GLuint program, GLsizei size, GLsizei* length, GLenum* format, void* data)
{
    Record("glGetProgramBinary", program, size);
    const int written = FailsNow(Fake().failBinaryIn) ? 0 : std::min<int>(size, Fake().binarySize);
    *length = written;
    *format = 0x1234;
    memset(data, static_cast<int>(program), written);
}

void FakeGetShaderiv(GLuint shader, GLenum what, GLint* value)
{
    Record("glGetShaderiv", shader, what);
    if (what == GL_COMPILE_STATUS)
        *value = state.compiled[shader];
}

void FakeGetProgramiv(GLuint program, GLenum what, GLint* value)
{
    Record("glGetProgramiv", program, what);
    if (what == GL_LINK_STATUS)
        *value = state.linked[program];
    else if (what == GL_PROGRAM_BINARY_LENGTH)
        *value = Fake().binarySize;
}

void InfoLog(const char* name, GLuint id, GLsizei size, GLsizei* length, GLchar* text)
{
    Record(name, id, size);
    const int written = snprintf(text, size, "it failed");
    if (length)
        *length = written;
}

void FakeGetShaderInfoLog(GLuint shader, GLsizei size, GLsizei* length, GLchar* text)
{
    InfoLog("glGetShaderInfoLog", shader, size, length, text);
}

void FakeGetProgramInfoLog(GLuint program, GLsizei size, GLsizei* length, GLchar* text)
{
    InfoLog("glGetProgramInfoLog", program, size, length, text);
}

GLint FakeGetUniformLocation(GLuint program, const GLchar* name)
{
    Record("glGetUniformLocation", program, std::string(name));
    if (name == Fake().missingName)
        return -1;
    const int next = static_cast<int>(state.locations.size());
    return state.locations.try_emplace({program, name}, next).first->second;
}

GLuint FakeGetUniformBlockIndex(GLuint program, const GLchar* name)
{
    Record("glGetUniformBlockIndex", program, std::string(name));
    return name == Fake().missingName ? GL_INVALID_INDEX : static_cast<GLuint>(name[0]);
}

void FakeUseProgram(GLuint program)
{
    Record("glUseProgram", program);
    state.program = program;
}

void FakePixelStorei(GLenum what, GLint value)
{
    Record("glPixelStorei", what, value);
    if (what == GL_UNPACK_ALIGNMENT)
        state.alignment = value;
    else if (what == GL_UNPACK_ROW_LENGTH)
        state.rowLength = value;
}

void FakeViewport(GLint x, GLint y, GLsizei width, GLsizei height)
{
    Record("glViewport", x, y, width, height);
    const GLint viewport[] = {x, y, width, height};
    std::copy_n(viewport, 4, state.viewport);
}

void FakeTexImage2D(GLenum target, GLint level, GLint internal, GLsizei width, GLsizei height, GLint border,
                    GLenum format, GLenum type, const void* data)
{
    Record("glTexImage2D", target, level, internal, width, height, border, format, type,
           Pixels(data, width, height, format, type));
}

void FakeTexImage3D(GLenum target, GLint level, GLint internal, GLsizei width, GLsizei height, GLsizei depth,
                    GLint border, GLenum format, GLenum type, const void* data)
{
    Record("glTexImage3D", target, level, internal, width, height, depth, border, format, type,
           Pixels(data, width, height * depth, format, type));
    state.layered[state.textures[{state.unit, target}]] = static_cast<size_t>(width) * height * depth;
}

void FakeTexSubImage2D(GLenum target, GLint level, GLint x, GLint y, GLsizei width, GLsizei height, GLenum format,
                       GLenum type, const void* data)
{
    Record("glTexSubImage2D", target, level, x, y, width, height, format, type,
           Pixels(data, width, height, format, type));
}

void FakeReadPixels(GLint x, GLint y, GLsizei width, GLsizei height, GLenum format, GLenum type, void* pixels)
{
    Record("glReadPixels", x, y, width, height, format, type);
    Fill(pixels, width * height * PixelSize(format, type));
}

void FakeGetTexImage(GLenum target, GLint level, GLenum format, GLenum type, void* pixels)
{
    // Other sizes are not known here, so the texture stays what the caller has put into the memory.
    Record("glGetTexImage", target, level, format, type);
    if (target != GL_TEXTURE_2D_ARRAY || type != GL_FLOAT)
        return;
    const size_t size = state.layered[state.textures[{state.unit, target}]];
    for (size_t i = 0; i < size; i++) // depths from 0 to 1
        static_cast<float*>(pixels)[i] = static_cast<float>((i * 37 + state.last['r']) % 1001) / 1000.0f;
    state.last['r'] += 11;
}

GLenum FakeGetError()
{
    Record("glGetError");
    if (Fake().errors.empty())
        return GL_NO_ERROR;
    const GLenum error = Fake().errors.front();
    Fake().errors.pop_front();
    return error;
}

const char* const Extensions[] = {"GL_ARB_clip_control", "GL_KHR_debug", "GL_ARB_texture_storage",
                                  "GL_ARB_get_program_binary", "GL_EXT_texture_filter_anisotropic"};

void FakeGetIntegerv(GLenum what, GLint* value)
{
    Record("glGetIntegerv", what);
    switch (what)
    {
        case GL_VIEWPORT:
            std::copy_n(state.viewport, 4, value);
            break;
        case GL_CONTEXT_FLAGS:
            *value = static_cast<GLint>(Fake().contextFlags);
            break;
        case GL_NUM_EXTENSIONS:
            *value = static_cast<GLint>(std::size(Extensions) + !Fake().vendorExtension.empty());
            *value -= static_cast<GLint>(Fake().missingExtensions);
            if (Fake().hideExtensions)
                *value = 0;
            break;
        case GL_MAX_SAMPLES:
            *value = Fake().maxSamples;
            break;
        case GL_CURRENT_PROGRAM:
            *value = static_cast<GLint>(state.program);
            break;
        case GL_VERTEX_ARRAY_BINDING:
            *value = static_cast<GLint>(state.vao);
            break;
        case GL_ARRAY_BUFFER_BINDING:
            *value = static_cast<GLint>(state.buffers[GL_ARRAY_BUFFER]);
            break;
        case GL_DRAW_FRAMEBUFFER_BINDING:
            *value = static_cast<GLint>(state.drawFramebuffer);
            break;
        case GL_READ_FRAMEBUFFER_BINDING:
            *value = static_cast<GLint>(state.readFramebuffer);
            break;
        case GL_TEXTURE_BINDING_2D:
            *value = static_cast<GLint>(state.textures[{state.unit, GL_TEXTURE_2D}]);
            break;
        case GL_TEXTURE_BINDING_2D_ARRAY:
            *value = static_cast<GLint>(state.textures[{state.unit, GL_TEXTURE_2D_ARRAY}]);
            break;
        case 0x9048: // GPU_MEMORY_INFO_TOTAL_AVAILABLE_MEMORY_NVX
            *value = Fake().memoryInfo[0];
            break;
        case 0x87fc: // TEXTURE_FREE_MEMORY_ATI
            std::copy_n(Fake().memoryInfo, 4, value);
            break;
        default:
            Fake().Note("unknown query", what);
    }
}

void FakeGetFloatv(GLenum what, GLfloat* value)
{
    Record("glGetFloatv", what);
    if (Fake().maxAnisotropy > 0)
        *value = Fake().maxAnisotropy;
}

const GLubyte* FakeGetString(GLenum what)
{
    const char* text = what == GL_VERSION ? "3.3.0 Fake" : what == GL_VENDOR ? "Vendor" : "Renderer";
    return reinterpret_cast<const GLubyte*>(text);
}

const GLubyte* FakeGetStringi(GLenum, GLuint index)
{
    index += Fake().missingExtensions;
    const char* text = index < std::size(Extensions) ? Extensions[index] : Fake().vendorExtension.c_str();
    return reinterpret_cast<const GLubyte*>(text);
}

void FakeDebugMessageCallback(GLDEBUGPROC, const void*)
{
    Record("glDebugMessageCallback");
}

typedef void (*Function)();

const std::map<std::string, Function>& Functions()
{
#define ENTRY(name)                                        \
    {                                                      \
        "gl" #name, reinterpret_cast<Function>(Fake##name) \
    }
#define PAIR(name) ENTRY(Gen##name), ENTRY(Delete##name)
    static const std::map<std::string, Function> functions = {
        PAIR(Buffers),
        PAIR(Framebuffers),
        PAIR(Renderbuffers),
        PAIR(Samplers),
        PAIR(Textures),
        PAIR(VertexArrays),
        ENTRY(ActiveTexture),
        ENTRY(AttachShader),
        ENTRY(BindBuffer),
        ENTRY(BindBufferBase),
        ENTRY(BindFramebuffer),
        ENTRY(BindRenderbuffer),
        ENTRY(BindSampler),
        ENTRY(BindTexture),
        ENTRY(BindVertexArray),
        ENTRY(BlendFunc),
        ENTRY(BlendFuncSeparate),
        ENTRY(BlitFramebuffer),
        ENTRY(BufferData),
        ENTRY(BufferSubData),
        ENTRY(CheckFramebufferStatus),
        ENTRY(Clear),
        ENTRY(ClearColor),
        ENTRY(ClearDepth),
        ENTRY(ClipControl),
        ENTRY(ColorMask),
        ENTRY(CompileShader),
        ENTRY(CompressedTexSubImage2D),
        ENTRY(CopyTexSubImage2D),
        ENTRY(CreateProgram),
        ENTRY(CreateShader),
        ENTRY(CullFace),
        ENTRY(DebugMessageCallback),
        ENTRY(DebugMessageControl),
        ENTRY(DeleteProgram),
        ENTRY(DeleteShader),
        ENTRY(DepthFunc),
        ENTRY(DepthMask),
        ENTRY(Disable),
        ENTRY(DrawArrays),
        ENTRY(DrawBuffer),
        ENTRY(DrawElements),
        ENTRY(DrawElementsInstanced),
        ENTRY(Enable),
        ENTRY(EnableVertexAttribArray),
        ENTRY(Flush),
        ENTRY(FramebufferRenderbuffer),
        ENTRY(FramebufferTexture2D),
        ENTRY(FramebufferTextureLayer),
        ENTRY(FrontFace),
        ENTRY(GenerateMipmap),
        ENTRY(GetError),
        ENTRY(GetFloatv),
        ENTRY(GetIntegerv),
        ENTRY(GetProgramBinary),
        ENTRY(GetProgramInfoLog),
        ENTRY(GetProgramiv),
        ENTRY(GetShaderInfoLog),
        ENTRY(GetShaderiv),
        ENTRY(GetString),
        ENTRY(GetStringi),
        ENTRY(GetTexImage),
        ENTRY(GetUniformBlockIndex),
        ENTRY(GetUniformLocation),
        ENTRY(LinkProgram),
        ENTRY(MapBuffer),
        ENTRY(MapBufferRange),
        ENTRY(PixelStorei),
        ENTRY(PolygonOffset),
        ENTRY(PopDebugGroup),
        ENTRY(ProgramBinary),
        ENTRY(ProgramParameteri),
        ENTRY(PushDebugGroup),
        ENTRY(ReadBuffer),
        ENTRY(ReadPixels),
        ENTRY(RenderbufferStorage),
        ENTRY(RenderbufferStorageMultisample),
        ENTRY(SamplerParameterf),
        ENTRY(SamplerParameteri),
        ENTRY(Scissor),
        ENTRY(ShaderSource),
        ENTRY(StencilFunc),
        ENTRY(StencilOp),
        ENTRY(TexImage2D),
        ENTRY(TexImage3D),
        ENTRY(TexParameterf),
        ENTRY(TexParameteri),
        ENTRY(TexStorage2D),
        ENTRY(TexSubImage2D),
        ENTRY(Uniform1f),
        ENTRY(Uniform1i),
        ENTRY(UniformBlockBinding),
        ENTRY(UniformMatrix4fv),
        ENTRY(UnmapBuffer),
        ENTRY(UseProgram),
        ENTRY(VertexAttribPointer),
        ENTRY(Viewport),
    };
    return functions;
}

int swapInterval = 0;

// What the window shows, as a hash. With GL33_PICTURES also as a file in that folder.
void NotePicture(SDL_Window* window)
{
    int width = 0, height = 0;
    SDL_GetWindowSizeInPixels(window, &width, &height);
    std::vector<uint8_t> pixels(static_cast<size_t>(width) * height * 4);
    GLint framebuffer = 0, buffer = 0, alignment = 0, rowLength = 0;
    glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &framebuffer);
    glGetIntegerv(GL_PIXEL_PACK_BUFFER_BINDING, &buffer);
    glGetIntegerv(GL_PACK_ALIGNMENT, &alignment);
    glGetIntegerv(GL_PACK_ROW_LENGTH, &rowLength);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, 0);
    glBindBuffer(GL_PIXEL_PACK_BUFFER, 0);
    glPixelStorei(GL_PACK_ALIGNMENT, 1);
    glPixelStorei(GL_PACK_ROW_LENGTH, 0);
    glReadPixels(0, 0, width, height, GL_RGBA, GL_UNSIGNED_BYTE, pixels.data());
    glBindFramebuffer(GL_READ_FRAMEBUFFER, framebuffer);
    glBindBuffer(GL_PIXEL_PACK_BUFFER, buffer);
    glPixelStorei(GL_PACK_ALIGNMENT, alignment);
    glPixelStorei(GL_PACK_ROW_LENGTH, rowLength);

    std::set<uint32_t> colors;
    for (size_t i = 0; i < pixels.size(); i += 4)
        colors.insert(pixels[i] << 16 | pixels[i + 1] << 8 | pixels[i + 2]);
    Fake().Note("colors", static_cast<int64_t>(colors.size()));
    Fake().out->Blob("picture", pixels.data(), pixels.size());
    if (const char* folder = getenv("GL33_PICTURES"))
    {
        static int number = 0;
        const std::string name =
            std::string(folder) + "/" + std::to_string(getpid()) + "_" + std::to_string(number++) + ".png";
        for (size_t i = 3; i < pixels.size(); i += 4)
            pixels[i] = 255;
        Poseidon::PNGWriter::WriteRGBA(name.c_str(), width, height, pixels.data());
    }
}

// Mesa's answer about free memory is not the same in every run. Here it is what the script wants.
PFNGLGETINTEGERVPROC realGetIntegerv = nullptr;
void GLAD_API_PTR GetIntegervRepeatable(GLenum name, GLint* values)
{
    if (name == 0x9048 || name == 0x87FC) // of GL_NVX_gpu_memory_info and GL_ATI_meminfo
        std::copy_n(Fake().memoryInfo, name == 0x9048 ? 1 : 4, values);
    else
        realGetIntegerv(name, values);
}
} // namespace

bool FakeGL::IsReal()
{
    static const bool isReal = getenv("GL33_REAL") != nullptr;
    return isReal;
}

// The linker sends calls of SDL's functions here.
extern "C"
{
    SDL_Window* __real_SDL_CreateWindow(const char* title, int w, int h, SDL_WindowFlags flags);
    SDL_Window* __wrap_SDL_CreateWindow(const char* title, int w, int h, SDL_WindowFlags flags)
    {
        if (FakeGL::IsReal())
            return __real_SDL_CreateWindow(title, w, h, flags);
        Record("window", w, h, flags);
        return __real_SDL_CreateWindow(title, w, h, flags & ~SDL_WINDOW_OPENGL);
    }
    SDL_GLContext __real_SDL_GL_CreateContext(SDL_Window* window);
    SDL_GLContext __wrap_SDL_GL_CreateContext(SDL_Window* window)
    {
        if (FakeGL::IsReal())
            return __real_SDL_GL_CreateContext(window);
        static int context;
        return Fake().context ? reinterpret_cast<SDL_GLContext>(&context) : nullptr;
    }
    bool __real_SDL_GL_DestroyContext(SDL_GLContext context);
    bool __wrap_SDL_GL_DestroyContext(SDL_GLContext context)
    {
        if (FakeGL::IsReal())
            return __real_SDL_GL_DestroyContext(context);
        return true;
    }
    SDL_FunctionPointer __real_SDL_GL_GetProcAddress(const char* name);
    // Null for a function that is missing here, so that calling it is noticed.
    SDL_FunctionPointer __wrap_SDL_GL_GetProcAddress(const char* name)
    {
        if (FakeGL::IsReal())
        {
            const SDL_FunctionPointer real = __real_SDL_GL_GetProcAddress(name);
            if (strcmp(name, "glGetIntegerv") != 0)
                return real;
            realGetIntegerv = reinterpret_cast<PFNGLGETINTEGERVPROC>(real);
            return reinterpret_cast<SDL_FunctionPointer>(GetIntegervRepeatable);
        }
        const auto found = Functions().find(name);
        return found == Functions().end() ? nullptr : found->second;
    }
    bool __real_SDL_GL_SetSwapInterval(int interval);
    bool __wrap_SDL_GL_SetSwapInterval(int interval)
    {
        if (FakeGL::IsReal())
            return __real_SDL_GL_SetSwapInterval(interval);
        Record("swap interval", interval);
        swapInterval = interval;
        return true;
    }
    bool __real_SDL_GL_GetSwapInterval(int* interval);
    bool __wrap_SDL_GL_GetSwapInterval(int* interval)
    {
        if (FakeGL::IsReal())
            return __real_SDL_GL_GetSwapInterval(interval);
        *interval = swapInterval;
        return true;
    }
    bool __real_SDL_GL_SwapWindow(SDL_Window* window);
    bool __wrap_SDL_GL_SwapWindow(SDL_Window* window)
    {
        if (FakeGL::IsReal())
        {
            NotePicture(window);
            return __real_SDL_GL_SwapWindow(window);
        }
        Record("swap");
        return true;
    }
    // ImGui_ImplOpenGL3_Init(const char*): it loads OpenGL by itself. Without it there is no overlay.
    bool __wrap__Z22ImGui_ImplOpenGL3_InitPKc(const char*)
    {
        return false;
    }
}
