#include "render_math.hpp"

#include <Poseidon/World/Entities/Vehicles/Plane.hpp>

using Oracle::Computed;
using Oracle::Dump;
using Oracle::Script;

static void Numbers(Script& script, Dump& out)
{
    script.Choice(3);
    const auto v = script.Floats<3>();
    for (float value : v)
    {
        Computed(out, "inv sqrt", InvSqrt(value));
        out.Int("round", toInt(value));
        out.Int("floor", toIntFloor(value));
        out.Int("ceil", toIntCeil(value));
    }
    const float a = v[0], b = v[1], c = v[2];
    Computed(out, "number", floatMax(a, b));
    Computed(out, "number", floatMin(a, b));
    float value = a;
    saturateMax(value, b);
    Computed(out, "number", value);
    value = a;
    saturateMin(value, b);
    Computed(out, "number", value);
    value = a;
    saturate(value, b, c);
    Computed(out, "number", value);
    Computed(out, "number", fastFmod(a, b));
    Computed(out, "number", AngleDifference(a, b));
}

static void Vectors(Script& script, Dump& out)
{
    const Vector3 a = Oracle::Vector(script), b = Oracle::Vector(script);
    const float f = script.Float();
    Computed(out, "number", a * b);
    Computed(out, "number", a.SquareSize());
    Computed(out, "number", a.Size());
    Computed(out, "number", a.InvSize());
    Computed(out, "number", a.SquareSizeXZ());
    Computed(out, "number", a.SizeXZ());
    Computed(out, "number", a.Distance(b));
    Computed(out, "number", a.Distance2(b));
    Computed(out, "number", a.CosAngle(b));
    Computed(out, "vector", a + b);
    Computed(out, "vector", a - b);
    Computed(out, "vector", -a);
    Computed(out, "vector", a * f);
    Computed(out, "vector", a.CrossProduct(b));
    Computed(out, "vector", a.Modulate(b));
    Computed(out, "vector", a.Normalized());
    Vector3 normalized = b;
    normalized.Normalize();
    Computed(out, "vector", normalized);
    Vector3 smaller = a, larger = a;
    CheckMinMax(smaller, larger, b);
    Computed(out, "smaller", smaller);
    Computed(out, "larger", larger);
}

static void Orientations(Script& script, Dump& out)
{
    const Matrix3 a = Oracle::Orientation(script), b = Oracle::Orientation(script);
    const float f = script.Float();
    const Vector3 v = Oracle::Vector(script);
    Computed(out, "scale", a.Scale());
    Computed(out, "inv scale", a.InvScale());
    Matrix3 scaled = a;
    scaled.SetScale(f);
    Computed(out, "with scale", scaled);
    Computed(out, "product", a * b);
    Computed(out, "product", a * v);
    Computed(out, "product", a * f);
    Computed(out, "sum", a + b);
    Computed(out, "difference", a - b);
    Computed(out, "inverse rotation", a.InverseRotation());
    Computed(out, "inverse scaled", a.InverseScaled());
    Computed(out, "inverse general", a.InverseGeneral());
    Computed(out, "normal transform", a.NormalTransform());
}

static void Directions(Script& script, Dump& out)
{
    const Vector3 a = Oracle::Vector(script), b = Oracle::Vector(script);
    Matrix3 matrix;
    matrix.SetDirectionAndUp(a, b);
    Computed(out, "direction and up", matrix);
    matrix.SetDirectionAndAside(a, b);
    Computed(out, "direction and aside", matrix);
    matrix.SetUpAndAside(a, b);
    Computed(out, "up and aside", matrix);
    matrix.SetUpAndDirection(a, b);
    Computed(out, "up and direction", matrix);
    Computed(out, "cross product", a.Tilda());
}

static void Transforms(Script& script, Dump& out)
{
    const Matrix4 a = Oracle::Transform(script), b = Oracle::Transform(script);
    const Vector3 v = Oracle::Vector(script);
    const float f = script.Float();
    Computed(out, "product", a * b);
    Computed(out, "transform", a.FastTransform(v));
    Computed(out, "rotate", a.Rotate(v));
    Matrix4 scaled = a;
    scaled.SetScale(f);
    Computed(out, "with scale", scaled);
    Computed(out, "inverse rotation", a.InverseRotation());
    Computed(out, "inverse scaled", a.InverseScaled());
    Computed(out, "inverse general", a.InverseGeneral());
    Computed(out, "translation", Matrix4(MTranslation, v));
    Vector3 projected;
    const float rhw = projected.SetPerspectiveProject(a, v);
    Computed(out, "project", projected);
    Computed(out, "rhw", rhw);
    const Poseidon::Plane plane(a.Position(), v);
    Poseidon::Plane moved = plane;
    moved.Transform(a, b);
    Computed(out, "plane", moved.Normal());
    const float numbers[] = {plane.D(), moved.D(), moved.Distance(v)};
    Computed(out, "plane", numbers, 3);
}

ORACLE_OP(render_math)
{
    static void (*const steps[])(Script&, Dump&) = {Numbers, Vectors, Orientations, Directions, Transforms};
    Oracle::Play(in, [&](Script& script) { steps[script.Choice(5)](script, out); });
}
