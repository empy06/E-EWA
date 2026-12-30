#include "Oracle.hpp"

#include <Poseidon/Asset/Formats/Common/FormatDetector.hpp>

#include <iterator>
#include <sstream>

using namespace Poseidon::Asset::Formats;

static void DumpInfo(Oracle::Dump& out, const FormatInfo& info)
{
    // In the order of DetectError.
    static const char* const errors[] = {"Cannot open",          "File too small",           "Cannot read version",
                                         "Unsupported MLOD",     "Unsupported ODOL",         "Unknown format",
                                         "Not a valid P3D file"};
    int error = -1;
    for (size_t i = 0; i < std::size(errors); i++)
    {
        if (info.errorMessage.starts_with(errors[i]))
        {
            error = static_cast<int>(i);
        }
    }
    out.Int("supported", info.isSupported);
    out.Int("error", error);
    out.Text("signature", info.signature);
    out.Int("version", info.version);
    out.Text("version", info.GetVersionString());
    out.Text("extension", info.extension);
}

ORACLE_OP(detect_header)
{
    DumpInfo(out, P3DFormatDetector::DetectFormat(in.path));
    std::istringstream stream(in.data);
    DumpInfo(out, P3DFormatDetector::DetectFormat(stream, "ext"));
}

// Input: the path of a file that may exist. Only ASCII, up to the first NUL.
ORACLE_OP(detect_path)
{
    std::string path;
    for (char c : in.data.substr(0, in.data.find('\0')))
    {
        if (static_cast<unsigned char>(c) < 0x80)
        {
            path += c;
        }
    }
    DumpInfo(out, P3DFormatDetector::DetectFormat(path));
}
