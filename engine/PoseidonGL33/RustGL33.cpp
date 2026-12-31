#include <PoseidonGL33/RustGL33.hpp>

#if POSEIDON_USE_RUST

#include <glad/gl.h>
#include <Poseidon/Foundation/Framework/Log.hpp>
#include <string_view>

namespace Poseidon
{
namespace
{

// clang-format off
const prs_gl Functions = {
        &glad_glActiveTexture,
        &glad_glAttachShader,
        &glad_glBindBuffer,
        &glad_glBindBufferBase,
        &glad_glBindFramebuffer,
        &glad_glBindRenderbuffer,
        &glad_glBindSampler,
        &glad_glBindTexture,
        &glad_glBindVertexArray,
        &glad_glBlendFuncSeparate,
        &glad_glBlitFramebuffer,
        &glad_glBufferData,
        &glad_glBufferSubData,
        &glad_glCheckFramebufferStatus,
        &glad_glClear,
        &glad_glClearColor,
        &glad_glClearDepth,
        &glad_glClipControl,
        &glad_glColorMask,
        &glad_glCompileShader,
        &glad_glCompressedTexSubImage2D,
        &glad_glCopyTexSubImage2D,
        &glad_glCreateProgram,
        &glad_glCreateShader,
        &glad_glCullFace,
        &glad_glDeleteBuffers,
        &glad_glDeleteFramebuffers,
        &glad_glDeleteProgram,
        &glad_glDeleteRenderbuffers,
        &glad_glDeleteSamplers,
        &glad_glDeleteShader,
        &glad_glDeleteTextures,
        &glad_glDeleteVertexArrays,
        &glad_glDepthFunc,
        &glad_glDepthMask,
        &glad_glDisable,
        &glad_glDrawArrays,
        &glad_glDrawBuffer,
        &glad_glDrawElements,
        &glad_glDrawElementsInstanced,
        &glad_glEnable,
        &glad_glEnableVertexAttribArray,
        &glad_glFlush,
        &glad_glFramebufferRenderbuffer,
        &glad_glFramebufferTexture2D,
        &glad_glFramebufferTextureLayer,
        &glad_glFrontFace,
        &glad_glGenBuffers,
        &glad_glGenFramebuffers,
        &glad_glGenRenderbuffers,
        &glad_glGenSamplers,
        &glad_glGenTextures,
        &glad_glGenVertexArrays,
        &glad_glGenerateMipmap,
        &glad_glGetError,
        &glad_glGetFloatv,
        &glad_glGetIntegerv,
        &glad_glGetProgramBinary,
        &glad_glGetProgramInfoLog,
        &glad_glGetProgramiv,
        &glad_glGetShaderInfoLog,
        &glad_glGetShaderiv,
        &glad_glGetStringi,
        &glad_glGetTexImage,
        &glad_glGetUniformBlockIndex,
        &glad_glGetUniformLocation,
        &glad_glLinkProgram,
        &glad_glMapBuffer,
        &glad_glMapBufferRange,
        &glad_glPixelStorei,
        &glad_glPolygonOffset,
        &glad_glPopDebugGroup,
        &glad_glProgramBinary,
        &glad_glProgramParameteri,
        &glad_glPushDebugGroup,
        &glad_glReadBuffer,
        &glad_glReadPixels,
        &glad_glRenderbufferStorage,
        &glad_glRenderbufferStorageMultisample,
        &glad_glSamplerParameterf,
        &glad_glSamplerParameteri,
        &glad_glScissor,
        &glad_glShaderSource,
        &glad_glStencilFunc,
        &glad_glStencilOp,
        &glad_glTexImage2D,
        &glad_glTexImage3D,
        &glad_glTexParameterf,
        &glad_glTexParameteri,
        &glad_glTexStorage2D,
        &glad_glTexSubImage2D,
        &glad_glUniform1f,
        &glad_glUniform1i,
        &glad_glUniformBlockBinding,
        &glad_glUniformMatrix4fv,
        &glad_glUnmapBuffer,
        &glad_glUseProgram,
        &glad_glVertexAttribPointer,
        &glad_glViewport,
        &GLAD_GL_ARB_clip_control,
};
// clang-format on

void WriteLog(int32_t level, const char* text, size_t size)
{
    const std::string_view message(text, size);
    switch (level)
    {
        case 0:
            LOG_DEBUG(Graphics, "{}", message);
            break;
        case 1:
            LOG_INFO(Graphics, "{}", message);
            break;
        case 2:
            LOG_WARN(Graphics, "{}", message);
            break;
        default:
            LOG_ERROR(Graphics, "{}", message);
            break;
    }
}

} // namespace

prs_gl33* RustGL33()
{
    static prs_gl33* const gl = prs_gl33_new(&Functions, WriteLog);
    return gl;
}

} // namespace Poseidon

#endif // POSEIDON_USE_RUST
