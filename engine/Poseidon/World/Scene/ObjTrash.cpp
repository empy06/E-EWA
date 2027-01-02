
#include <Poseidon/World/Scene/Object.hpp>
#include <Random/randomGen.hpp>
#include <Poseidon/World/Terrain/Landscape.hpp>
#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/Math3DP.hpp>
#include <Poseidon/Foundation/Math/V3Quads.hpp>
#include <Poseidon/Foundation/Types/Pointers.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/WorldScene.h>
#endif

namespace Poseidon::Foundation
{
template class Ref<ConvexComponent>;
} // namespace Poseidon::Foundation

void Shape::MakeDestroyed(float yOffset, Vector3Par bCenter, int seed, float coef)
{
    // hold all points on ground level
    int i;
    for (i = 0; i < NPos(); i++)
    {
        V3& pos = SetPos(i);
#if POSEIDON_USE_RUST
        const int iSeed = toIntFloor(pos[0] + pos[1] + pos[2]) & (0x3ff + seed);
        float randTable[1024] = {};
        randTable[static_cast<unsigned int>(iSeed) & 0x3ffu] = GRandGen.RandomValue(iSeed);
        randTable[(static_cast<unsigned int>(iSeed) + 1u) & 0x3ffu] = GRandGen.RandomValue(iSeed + 1);
        randTable[(static_cast<unsigned int>(iSeed) + 2u) & 0x3ffu] = GRandGen.RandomValue(iSeed + 2);
        randTable[(static_cast<unsigned int>(iSeed) + 3u) & 0x3ffu] = GRandGen.RandomValue(iSeed + 3);
        const float inPos[3] = {pos[0], pos[1], pos[2]};
        float outPos[3] = {};
        prs_make_destroyed_vertex(inPos, yOffset, seed, coef, randTable, outPos);
        pos[0] = outPos[0];
        pos[1] = outPos[1];
        pos[2] = outPos[2];
        ClipFlags clip = Clip(i);
        clip = static_cast<ClipFlags>(prs_clip_land_keep_flags(clip, ClipLandMask, ClipLandKeep));
        SetClip(i, clip);
#else
        float yFactor = pos[1] + yOffset; // old Y coordinate
        saturateMax(yFactor, 0.1);
        int iSeed = toIntFloor(pos[0] + pos[1] + pos[2]) & 0x3ff + seed;
        // randomize height above ground level
        pos[1] = ((1 - GRandGen.RandomValue(iSeed) * 0.2 * coef) * yFactor +
                  (GRandGen.RandomValue(iSeed + 1) - 0.5) * 0.1 * coef - yOffset);
        // randomize position
        pos[0] += (GRandGen.RandomValue(iSeed + 2) - 0.5) * yFactor * 0.25 * coef;
        pos[2] += (GRandGen.RandomValue(iSeed + 3) - 0.5) * yFactor * 0.55 * coef;
        ClipFlags clip = Clip(i);
        clip &= ~ClipLandMask;
        clip |= ClipLandKeep;
        SetClip(i, clip);
#endif
    }
    CalculateHints();
    ClearOriginalPos();
    // normal recalculation necessary
    RecalculateNormals(true);
}

void Shape::MakeTreeDestroyed(float yOffset, Vector3Par bCenter, int seed, float coef)
{
    // hold all points on ground level
    int i;
    for (i = 0; i < NPos(); i++)
    {
        V3& pos = SetPos(i);
#if POSEIDON_USE_RUST
        const int iSeed = toIntFloor(pos[0] + pos[1] + pos[2]) & (0x3ff + seed);
        float randTable[1024] = {};
        randTable[static_cast<unsigned int>(iSeed) & 0x3ffu] = GRandGen.RandomValue(iSeed);
        randTable[(static_cast<unsigned int>(iSeed) + 1u) & 0x3ffu] = GRandGen.RandomValue(iSeed + 1);
        randTable[(static_cast<unsigned int>(iSeed) + 2u) & 0x3ffu] = GRandGen.RandomValue(iSeed + 2);
        randTable[(static_cast<unsigned int>(iSeed) + 3u) & 0x3ffu] = GRandGen.RandomValue(iSeed + 3);
        randTable[(static_cast<unsigned int>(iSeed) + 4u) & 0x3ffu] = GRandGen.RandomValue(iSeed + 4);
        const float inPos[3] = {pos[0], pos[1], pos[2]};
        float outPos[3] = {};
        prs_make_tree_destroyed_vertex(inPos, yOffset, seed, coef, randTable, outPos);
        pos[0] = outPos[0];
        pos[1] = outPos[1];
        pos[2] = outPos[2];
        ClipFlags clip = Clip(i);
        clip = static_cast<ClipFlags>(prs_clip_land_keep_flags(clip, ClipLandMask, ClipLandKeep));
        SetClip(i, clip);
#else
        float yFactor = pos[1] + yOffset; // old Y coordinate
        saturateMax(yFactor, 0.1);
        int iSeed = toIntFloor(pos[0] + pos[1] + pos[2]) & 0x3ff + seed;
        // randomize height above ground level
        pos[1] = ((GRandGen.RandomValue(iSeed) * 0.1 + 0.05) * yFactor +
                  (GRandGen.RandomValue(iSeed + 1) - 0.5) * 0.05 * coef - yOffset);
        // randomize position
        pos[0] += (GRandGen.RandomValue(iSeed + 2) - 0.5) * yFactor * 0.25 * coef;
        pos[2] += (GRandGen.RandomValue(iSeed + 3) - 0.5) * yFactor * 0.55 * coef;
        pos[0] += (1 - GRandGen.RandomValue(iSeed + 4) * 0.2 * coef) * yFactor;
        ClipFlags clip = Clip(i);
        clip &= ~ClipLandMask;
        clip |= ClipLandKeep;
        SetClip(i, clip);
#endif
    }
    CalculateHints();
    ClearOriginalPos();
    // normal recalculation necessary
    RecalculateNormals(true);
}

LODShape* LODShapeWithShadow::MakeDestroyed(float coef)
{
    if (!_destroyed)
    {
        _destroyed = new LODShape(*this);
        if (NLevels() > 0)
        {
            int seed = toIntFloor(GRandGen.RandomValue() * 2048);
            float yOffset = -Level(0)->Min().Y();
            for (int level = 0; level < NLevels(); level++)
            {
                Shape* shape = _destroyed->Level(level);
                if (shape)
                {
                    shape->MakeDestroyed(yOffset, _destroyed->BoundingCenter(), seed, coef);
#if USE_QUADS
                    if (shape->PosQuad().Size() >= 0)
                    {
                        shape->ConvertToQArray();
                    }
#endif
                }
            }
        }
        _destroyed->OrSpecial(NoShadow);
        _destroyed->LockAutoCenter(true);
        _destroyed->CalculateMinMax(true);
        // _destroyed convex components not used
        _destroyed->_geomComponents->Clear();
    }
    return _destroyed;
}

LODShape* LODShapeWithShadow::MakeTreeDestroyed(float coef)
{
    if (!_destroyed)
    {
        _destroyed = new LODShape(*this);
        if (NLevels() > 0)
        {
            int seed = toIntFloor(GRandGen.RandomValue() * 2048);
            float yOffset = -Level(0)->Min().Y();
            for (int level = 0; level < NLevels(); level++)
            {
                Shape* shape = _destroyed->Level(level);
                if (shape)
                {
                    shape->MakeTreeDestroyed(yOffset, _destroyed->BoundingCenter(), seed, coef);
#if USE_QUADS
                    if (shape->PosQuad().Size() >= 0)
                    {
                        shape->ConvertToQArray();
                    }
#endif
                }
            }
        }
        // leave bounding center as it is

        _destroyed->OrSpecial(NoShadow);
        _destroyed->LockAutoCenter(true);
        _destroyed->CalculateMinMax(true);
        // object disappeared for collisions
        _destroyed->_geomComponents->Clear();
    }
    return _destroyed;
}
