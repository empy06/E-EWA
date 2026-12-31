#pragma once

// Vectors and matrices for the scripts of the render_* ops. The counterpart of
// src/ops/render/math.rs.

#include "render.hpp"

#include <Poseidon/Foundation/Math/Math3D.hpp>

namespace Oracle
{
inline Vector3 Vector(Script& script)
{
    const auto v = script.Floats<3>();
    return Vector3(v[0], v[1], v[2]);
}

inline Matrix3 FromAxes(const Vector3& aside, const Vector3& up, const Vector3& direction)
{
    Matrix3 matrix;
    matrix.SetDirectionAside(aside);
    matrix.SetDirectionUp(up);
    matrix.SetDirection(direction);
    return matrix;
}

inline Matrix3 Orientation(Script& script)
{
    switch (script.Choice(6))
    {
        case 0:
        case 1:
        {
            const Vector3 aside = Vector(script), up = Vector(script), direction = Vector(script);
            return FromAxes(aside, up, direction);
        }
        case 2:
        case 3:
        {
            const auto angle = script.Floats<3>();
            const Matrix3 rotation =
                Matrix3(MRotationX, angle[0]) * Matrix3(MRotationY, angle[1]) * Matrix3(MRotationZ, angle[2]);
            const auto scale = script.Floats<3>();
            return Matrix3(MScale, scale[0], scale[1], scale[2]) * rotation;
        }
        case 4:
        {
            const Vector3 aside = Vector(script), up = aside * script.Float(), direction = Vector(script);
            return FromAxes(aside, up, direction);
        }
        default:
            return M3Identity;
    }
}

inline Matrix4 Transform(Script& script)
{
    Matrix4 matrix;
    matrix.SetOrientation(Orientation(script));
    matrix.SetPosition(Vector(script));
    return matrix;
}

inline void Computed(Dump& out, std::string_view key, const Vector3& v)
{
    const float numbers[] = {v.X(), v.Y(), v.Z()};
    Computed(out, key, numbers, 3);
}

inline void Computed(Dump& out, std::string_view key, const Matrix3& matrix)
{
    Computed(out, key, matrix.DirectionAside());
    Computed(out, key, matrix.DirectionUp());
    Computed(out, key, matrix.Direction());
}

inline void Computed(Dump& out, std::string_view key, const Matrix4& matrix)
{
    Computed(out, key, matrix.Orientation());
    Computed(out, key, matrix.Position());
}
} // namespace Oracle
