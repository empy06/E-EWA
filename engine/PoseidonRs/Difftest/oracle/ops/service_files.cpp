// The other side is in Difftest/src/ops/service/files.rs.

#include "../Oracle.hpp"

#include <Poseidon/Network/IntegrityCheck.hpp>
#include <Poseidon/Network/IpBan.hpp>
#include <Poseidon/Network/MultiplayerAuth.hpp>

#include <cstring>
#include <filesystem>
#include <fstream>
#include <sstream>

using namespace Poseidon;

ORACLE_OP(service_ban)
{
    // Lines alone, which may be anything here.
    std::istringstream lines(in.data);
    std::string line;
    while (std::getline(lines, line))
    {
        uint32_t address = 77;
        out.Int("ok", ParseIPv4(line.c_str(), address));
        out.Int("address", address);
        out.Text("text", static_cast<const char*>(FormatIPv4(address)));
        out.Int("mode", static_cast<int>(ParseBanMode(line.c_str())));
        out.Int("player", static_cast<int64_t>(MachineIdToPlayerId(line.c_str())));
    }

    FindArray<uint32_t> list;
    list.AddUnique(1);
    LoadIpBanList(in.path.c_str(), list);
    out.Int("count", list.Size());
    for (int i = 0; i < list.Size(); i++)
    {
        out.Int("address", list[i]);
    }
    const std::string saved = in.path + ".cpp.txt";
    SaveIpBanList(saved.c_str(), list);
    std::ifstream file(saved, std::ios::binary);
    std::stringstream text;
    text << file.rdbuf();
    out.Text("saved", text.str());
    std::filesystem::remove(saved);

    LoadIpBanList((in.path + ".missing").c_str(), list);
    out.Int("missing", list.Size());
}

ORACLE_OP(service_checksum)
{
    // Only files in the current folder are read.
    const std::filesystem::path path = std::filesystem::absolute(in.path);
    std::filesystem::current_path(path.parent_path());
    const std::string name = path.filename().string();
    int part[2] = {};
    memcpy(part, in.data.data(), std::min(in.data.size(), sizeof(part)));
    out.Int("part", CalculateDataCRC(name.c_str(), part[0], part[1]));
    out.Int("start", CalculateDataCRC(name.c_str(), 0, part[1]));
    out.Int("all", CalculateDataCRC(name.c_str(), 0, INT_MAX));
}
