// The other side is in Difftest/src/ops/service/json.rs.

#include "../Oracle.hpp"

#include <cjson/cJSON.h>
#include <cstring>

static void Describe(const cJSON* value, Oracle::Dump& out)
{
    if (cJSON_IsNull(value))
    {
        out.Int("null", 0);
    }
    else if (cJSON_IsBool(value))
    {
        out.Int("bool", cJSON_IsTrue(value));
    }
    else if (cJSON_IsNumber(value))
    {
        int64_t bits;
        memcpy(&bits, &value->valuedouble, sizeof(bits));
        out.Int("number", bits);
        out.Int("int", value->valueint);
        // As in GetMasterServerServiceJsonInt64.
        out.Int("int64", static_cast<int64_t>(value->valuedouble));
    }
    else if (cJSON_IsString(value))
    {
        out.Text("string", value->valuestring);
    }
    else
    {
        const bool isObject = cJSON_IsObject(value);
        out.Int(isObject ? "object" : "array", cJSON_GetArraySize(value));
        for (const cJSON* item = value->child; item; item = item->next)
        {
            if (isObject)
            {
                out.Text("key", item->string);
            }
            Describe(item, out);
        }
    }
}

ORACLE_OP(service_json)
{
    cJSON* root = cJSON_Parse(in.data.c_str());
    out.Int("ok", root != nullptr);
    if (!root)
    {
        return;
    }
    Describe(root, out);
    for (const char* key : {"", "a", "A", "token"})
    {
        out.Text("find", key);
        if (const cJSON* value = cJSON_GetObjectItemCaseSensitive(root, key))
        {
            Describe(value, out);
        }
        else
        {
            out.Int("none", 0);
        }
    }
    char* text = cJSON_PrintUnformatted(root);
    out.Text("written", text ? text : "(failed)");
    cJSON_free(text);
    cJSON_Delete(root);
}
