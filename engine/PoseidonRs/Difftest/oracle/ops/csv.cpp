#include "Oracle.hpp"

#include <Poseidon/Asset/Formats/Common/CsvReader.hpp>

using namespace Poseidon::Asset::Formats;

static void DumpStream(Oracle::Dump& out, const QIStream& stream)
{
    out.Int("pos", stream.tellg());
    out.Int("eof", stream.eof());
}

ORACLE_OP(csv)
{
    const int size = static_cast<int>(in.data.size());
    QIStream cells(in.data.data(), size);
    // Without the row reader nothing skips a comma or line end, so skip a byte here.
    for (int i = 0; i < 20; i++)
    {
        out.Text("cell", CsvReadCell(cells));
        DumpStream(out, cells);
        cells.get();
    }
    QIStream rows(in.data.data(), size);
    std::vector<std::string> row;
    while (CsvReadRow(rows, row))
    {
        out.Int("row", static_cast<int64_t>(row.size()));
        for (const std::string& cell : row)
        {
            out.Text("cell", cell);
        }
        DumpStream(out, rows);
    }
    DumpStream(out, rows);
    QIStream all(in.data.data(), size);
    out.Int("rows", static_cast<int64_t>(CsvReadAll(all).size()));
}
