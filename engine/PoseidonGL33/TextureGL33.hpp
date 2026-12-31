#ifdef _MSC_VER
#pragma once
#endif

#ifndef __TEXTURE_GL33_HPP
#define __TEXTURE_GL33_HPP

#include <Poseidon/Graphics/Textures/TextureBank.hpp>
#include <Poseidon/Graphics/Rendering/Colors.hpp>
#include <Poseidon/Foundation/Memory/MemFreeReq.hpp>

class TextureGL33;
class EngineGL33;

#if POSEIDON_USE_RUST
struct prs_gl33_level;
#else
class HMipCacheGL33 : public CLDLink
{
  public:
    TextureGL33* texture;

    USE_FAST_ALLOCATOR;
};

typedef HMipCacheGL33 HSysCacheGL33;

typedef CLList<HMipCacheGL33> GL33MipCacheRoot;
typedef GL33MipCacheRoot GL33SysCacheRoot;
#endif

struct TextureDescGL33
{
    int w, h;
    int nMipmaps;
    unsigned int internalFormat; // GL internal format (e.g. GL_RGBA8)
    unsigned int pixelFormat;    // GL pixel format (e.g. GL_BGRA)
    unsigned int pixelType;      // GL pixel type (e.g. GL_UNSIGNED_BYTE)
    bool compressed;
};

Poseidon::PacFormat UploadFormatForTextureGL33(Poseidon::PacFormat format, bool interpolate);

#if POSEIDON_USE_RUST

// What the tests use of it. The surfaces of textures are in Rust.
class SurfaceInfoGL33
{
  public:
    static int CalculateSize(const TextureDescGL33& desc, Poseidon::PacFormat format, int totalSize = -1);
    unsigned int GetTexture() const { return 0; }
};

#else

class SurfaceInfoGL33
{
  private:
    unsigned int _texture = 0; // GLuint texture object

    static int _nextId;
    int _id;

  public:
    int _totalSize;
    int _usedSize;
    int _w, _h;
    int _nMipmaps;
    Poseidon::PacFormat _format;

    int SizeExpected() const { return _totalSize; }
    int SizeUsed() const { return _usedSize; }
    int GetCreationID() const { return _id; }

    static int CalculateSize(const TextureDescGL33& desc, Poseidon::PacFormat format, int totalSize = -1);
    int CreateSurface(const TextureDescGL33& desc, Poseidon::PacFormat format, int totalSize = -1);
    void Free(bool lastRef, int refValue = 0);

    unsigned int GetTexture() const { return _texture; }
    void SetTexture(unsigned int tex) { _texture = tex; }
};

#endif // POSEIDON_USE_RUST

#define ASSERT_INIT() PoseidonAssert(_initialized);

class TextureGL33 : public Texture
{
    typedef Texture base;

    friend class TextBankGL33;
    friend class EngineGL33;

  private:
    SRef<Poseidon::ITextureSource> _src;

    Ref<TextureGL33> _interpolate;
    float _iFactor;

#if POSEIDON_USE_RUST
    // Its number in Rust, which has its surfaces, how many levels are used, and what is loaded of them.
    const size_t _texture;
    bool _initialized;
#else
    bool _isDetail;
    bool _useDetail;
    bool _initialized;
    bool _dynamicMipmapped = false; // UpdateRGBA regenerates the mip chain when true

    int _maxSize;

    int _nMipmaps;
#endif
    PacLevelMem _mipmaps[MAX_MIPMAPS];

#if !POSEIDON_USE_RUST
    SurfaceInfoGL33 _surface;      // GPU texture
    SurfaceInfoGL33 _smallSurface; // small GPU texture
#endif

    signed char _alphaClass = -1; // cached GetAlphaClass() verdict (-1 = not computed)

#if !POSEIDON_USE_RUST
    signed char _largestUsed;
    signed char _smallLoaded;
    signed char _levelLoaded;
    signed char _levelNeededThisFrame;
    signed char _levelNeededLastFrame;
    signed char _inUse;

    HMipCacheGL33* _cache;

    unsigned int GetSmallHandle() const { return _smallSurface.GetTexture(); }
    unsigned int GetBigHandle() const { return _surface.GetTexture(); }

    int LevelNeeded() const
    {
        return (_levelNeededThisFrame < _levelNeededLastFrame ? _levelNeededThisFrame : _levelNeededLastFrame);
    }
#endif

  public:
    TextureGL33();
    ~TextureGL33() override;

#if POSEIDON_USE_RUST
    // Virtual because the program without OpenGL has a caller, but not this.
    virtual unsigned int GetHandle() const;

  private:
    Poseidon::AlphaStats::Kind ScanTopMipAlphaClass(); // decode top mip + ClassifyAlpha (multi-bit alpha only)

    // Read a level into memory for Rust. The context is the texture. The second one warns.
    static bool ReadLevel(void* context, int part, int index, const prs_gl33_level* level, void* memory);
    static bool LoadLevel(void* context, int part, int index, const prs_gl33_level* level, void* memory);

  public:
#else
    void InitDesc(TextureDescGL33& desc, int levelMin, bool enableDXT);

    int LoadLevels(int levelMin);
    int UploadToGPU(SurfaceInfoGL33& surface, int levelMin);

    unsigned int GetHandle() const
    {
        unsigned int handle = GetBigHandle();
        return handle ? handle : GetSmallHandle();
    }

    const SurfaceInfoGL33& GetSurface() const { return _surface.GetTexture() ? _surface : _smallSurface; }

  private:
    void MemoryReleased();
    Poseidon::AlphaStats::Kind ScanTopMipAlphaClass(); // decode top mip + ClassifyAlpha (multi-bit alpha only)

    int TotalSize(int levelMin) const;
    void ReleaseSmall(bool store = false);
    int LoadSmall();

  public:
    void ReleaseMemory(bool store = false);
    void ReuseMemory(SurfaceInfoGL33& surf);
#endif

    bool IsAlpha() const override
    {
        ASSERT_INIT();
        return _src && _src->IsAlpha();
    }
#if POSEIDON_USE_RUST
    int AMaxSize() const override;
#else
    int AMaxSize() const override { return _maxSize; }
#endif
    void SetMaxSize(int size) override;
    void SetMultitexturing(int type) override;

    bool VerifyChecksum(const Poseidon::MipInfo& mip) const override;

    void SetMipmapRange(int min, int max) override;

    int Init(const char* name);

    // Dynamic texture from raw RGBA pixel data (font atlas, etc.).
    bool InitFromRGBA(int w, int h, const void* rgba, uint32_t size, bool mipmap = false);
    void UpdateRGBA(const void* rgba, uint32_t size);
    void DoLoadHeaders();
    void PreloadHeaders();

    void LoadHeadersNV() const
    {
        if (_initialized)
            return;
        const_cast<TextureGL33*>(this)->DoLoadHeaders();
    }

    void LoadHeaders() override;

    const PacLevelMem* Mipmap(int level) const
    {
        ASSERT_INIT();
        return &_mipmaps[level];
    }

    const AbstractMipmapLevel& AMipmap(int level) const override
    {
        ASSERT_INIT();
        return _mipmaps[level];
    }
    AbstractMipmapLevel& AMipmap(int level) override
    {
        ASSERT_INIT();
        return _mipmaps[level];
    }

#if POSEIDON_USE_RUST
    int ANMipmaps() const override;
#else
    int NMipmaps() const
    {
        ASSERT_INIT();
        return _nMipmaps;
    }
    int ANMipmaps() const override
    {
        ASSERT_INIT();
        return _nMipmaps;
    }
#endif
    void ASetNMipmaps(int n) override;
    int AWidth(int level = 0) const override
    {
        LoadHeadersNV();
        return _mipmaps[level]._w;
    }
    int AHeight(int level = 0) const override
    {
        LoadHeadersNV();
        return _mipmaps[level]._h;
    }
    bool IsTransparent() const override
    {
        ASSERT_INIT();
        return _src && _src->IsTransparent();
    }

    Poseidon::AlphaStats::Kind GetAlphaClass() override;

    Color GetPixel(int level, float u, float v) const override;
    Color GetColor() override
    {
        LoadHeaders();
        return _src ? _src->GetAverageColor() : HBlack;
    }

    int Width(int level) const
    {
        ASSERT_INIT();
        return _mipmaps[level]._w;
    }
    int Height(int level) const
    {
        ASSERT_INIT();
        return _mipmaps[level]._h;
    }

#if !POSEIDON_USE_RUST
    void CacheUse(GL33MipCacheRoot& list);
#endif

    NoCopy(TextureGL33);
    USE_FAST_ALLOCATOR
};

class TextBankGL33 : public AbstractTextBank
{
    typedef AbstractTextBank base;

    friend class TextureGL33;

#if !POSEIDON_USE_RUST
    int _maxTextureMemory;
    int _limitAllocatedTextures;
    int _reserveTextureMemory;

    int _maxSmallTexturePixels;
#endif

    LLinkArray<TextureGL33> _texture;
    Ref<TextureGL33> _detail;
    Ref<TextureGL33> _specular;
    Ref<TextureGL33> _grass;
    Ref<TextureGL33> _waterBump;

#if !POSEIDON_USE_RUST
    AutoArray<SurfaceInfoGL33> _freeTextures;

    int _totalAllocated;

    EngineGL33* _engine;
#endif

    // Memory-budget observability only. GPU eviction must run on the render
    // thread (the frame-LRU in StartFrame/FinishFrame already self-caps to
    // _maxTextureMemory), so this probe reports residency but exposes no Free
    // hook to the (possibly off-thread) global pressure path.
    Poseidon::Foundation::MemoryDomainProbe _memProbe;

#if !POSEIDON_USE_RUST
    GL33MipCacheRoot _thisFrameWholeUsed;
    GL33MipCacheRoot _lastFrameWholeUsed;
    GL33MipCacheRoot _thisFramePartialUsed;
    GL33MipCacheRoot _lastFramePartialUsed;
    GL33MipCacheRoot _previousUsed;

    int _thisFrameCopied;
    int _loadBoostFrames = 0; // frames left with the mip-upload budget lifted
    int _thisFrameAlloc;
#endif

  public:
    TextBankGL33(EngineGL33* engine);
    ~TextBankGL33() override;

#if !POSEIDON_USE_RUST
    int FreeTextureMemory();
#endif

  private:
#if !POSEIDON_USE_RUST
    void CheckTextureMemory();
#endif
    void InitDetailTextures();

  public:
    int NTextures() const override { return _texture.Size(); }
    Texture* GetTexture(int i) const override { return _texture[i]; }

    void Compact() override;

    void Preload() override;
    void FlushTextures() override;
    void ForceReloadAll() override; // viewer F5 hot-reload — see TextBankGL33_Cache.cpp
    void FlushBank(QFBank* bank) override;

  protected:
    int FindFree();

    TextureGL33* Copy(int from);
    int Find(RStringB name1, TextureGL33* interpolate = nullptr);

#if !POSEIDON_USE_RUST
    int FindSurface(int w, int h, int nMipmaps, Poseidon::PacFormat format,
                    const AutoArray<SurfaceInfoGL33>& array) const;

    int FindReleased(int w, int h, int nMipmaps, Poseidon::PacFormat format) const
    {
        return FindSurface(w, h, nMipmaps, format, _freeTextures);
    }
    void AddReleased(SurfaceInfoGL33& surf);
    void UseReleased(SurfaceInfoGL33& surf, const TextureDescGL33& desc, Poseidon::PacFormat format);

    void Reuse(SurfaceInfoGL33& surf, const TextureDescGL33& desc, Poseidon::PacFormat format);
    void DeleteLastReleased();
#endif

  public:
    Ref<Texture> Load(RStringB name) override;
    Ref<Texture> LoadInterpolated(RStringB n1, RStringB n2, float factor) override;

    Texture* CreateDynamic(int w, int h, const void* rgba, uint32_t size, bool mipmap = false) override;
    void UpdateDynamic(Texture* tex, const void* rgba, uint32_t size) override;

#if POSEIDON_USE_RUST
    void StartFrame() override;
    void BoostLoadBudget(int frames) override;
#else
    void StopAll();

    void StartFrame() override;
    void BoostLoadBudget(int frames) override
    {
        if (frames > _loadBoostFrames)
            _loadBoostFrames = frames;
    }
#endif
    void FinishFrame() override;

    Poseidon::MipInfo UseMipmap(Texture* texture, int level, int levelTop) override;
    TextureGL33* GetDetailTexture() const { return _detail; }
    TextureGL33* GetGrassTexture() const { return _grass; }
    TextureGL33* GetSpecularTexture() const { return _specular; }
    TextureGL33* GetWaterBumpMap() const { return _waterBump; }

    bool VerifyChecksums() override;
#if !POSEIDON_USE_RUST
    bool ReserveMemory(GL33MipCacheRoot& root, int limit);
    bool ReserveMemory(int size);
    bool ForcedReserveMemory(int size);
#endif
    void ReleaseAllTextures() override;

#if !POSEIDON_USE_RUST
    int CreateGPUSurface(SurfaceInfoGL33& surface, const TextureDescGL33& desc, Poseidon::PacFormat format,
                         int totalSize);

    void ReportTextures(const char* name);
#endif

    NoCopy(TextBankGL33);
};

#endif
