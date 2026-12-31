// The other side is in Difftest/src/ops/service/xml.rs.

#include "../Oracle.hpp"

#include <Poseidon/Network/XML/Xml.hpp>

namespace
{
class Recorder : public SAXParser
{
  public:
    Recorder(Oracle::Dump& out, int limit) : _out(out), _limit(limit) {}

    void OnStartDocument() override { _out.Int("start", 0); }
    void OnEndDocument() override { _out.Int("end", 0); }
    void OnStartElement(RString name, XMLAttributes& attributes) override
    {
        _out.Text("element", static_cast<const char*>(name));
        for (int i = 0; i < attributes.Size(); i++)
        {
            _out.Text("name", static_cast<const char*>(attributes[i].name));
            _out.Text("value", static_cast<const char*>(attributes[i].value));
        }
        Count();
    }
    void OnEndElement(RString name) override
    {
        _out.Text("close", static_cast<const char*>(name));
        Count();
    }
    void OnCharacters(RString chars) override
    {
        _out.Text("text", static_cast<const char*>(chars));
        Count();
    }

  private:
    void Count()
    {
        if (--_limit == 0)
        {
            Abort();
        }
    }

    Oracle::Dump& _out;
    int _limit;
};
} // namespace

ORACLE_OP(service_xml)
{
    // The first byte says after how many events to stop.
    if (in.data.empty())
    {
        return;
    }
    QIStream stream(in.data.data() + 1, static_cast<int>(in.data.size() - 1));
    Recorder parser(out, static_cast<uint8_t>(in.data[0]));
    out.Int("ok", parser.Parse(stream));
    out.Int("pos", stream.tellg());
    out.Int("eof", stream.eof());
    out.Int("fail", stream.fail());
}
