// Bounded JSON for DevTools messages, tab snapshots and replies.
#include "page.h"

#include <cmath>
#include <cstring>

const Json Json::null;

const Json &Json::operator[](const char *key) const {
  if (type == Object)
    for (auto &entry : o)
      if (entry.first == key)
        return entry.second;
  return null;
}
bool Json::has(const char *key) const {
  if (type == Object)
    for (auto &entry : o)
      if (entry.first == key)
        return true;
  return false;
}
Json &Json::set(const std::string &key, Json value) {
  type = Object;
  for (auto &entry : o)
    if (entry.first == key) {
      entry.second = std::move(value);
      return *this;
    }
  o.emplace_back(key, std::move(value));
  return *this;
}
Json &Json::push(Json value) {
  type = Array;
  a.push_back(std::move(value));
  return *this;
}
void Json::erase(const char *key) {
  for (size_t i = 0; i < o.size(); i++)
    if (o[i].first == key) {
      o.erase(o.begin() + i);
      return;
    }
}

// A reply must be valid UTF-8 even when a page supplied the text.
static void quote(std::string &out, const std::string &in) {
  const char *s = in.data();
  size_t n = in.size();
  char *valid = nullptr;
  if (!g_utf8_validate(s, (gssize)n, nullptr)) {
    valid = g_utf8_make_valid(s, (gssize)n);
    s = valid;
    n = strlen(valid);
  }
  out += '"';
  for (size_t i = 0; i < n; i++) {
    unsigned char c = (unsigned char)s[i];
    switch (c) {
      case '"': out += "\\\""; break;
      case '\\': out += "\\\\"; break;
      case '\n': out += "\\n"; break;
      case '\r': out += "\\r"; break;
      case '\t': out += "\\t"; break;
      default:
        if (c < 0x20 || c == 0x7f) {
          char escaped[8];
          snprintf(escaped, sizeof(escaped), "\\u%04x", c);
          out += escaped;
        } else {
          out += (char)c;
        }
    }
  }
  out += '"';
  g_free(valid);
}

void Json::dump(std::string &out) const {
  switch (type) {
    case Null: out += "null"; break;
    case Bool: out += b ? "true" : "false"; break;
    case Number: {
      char digits[40];
      if (!std::isfinite(n)) {
        out += "null";
        break;
      }
      if (n == std::floor(n) && std::fabs(n) < 9007199254740992.0)
        snprintf(digits, sizeof(digits), "%.0f", n);
      else
        g_ascii_formatd(digits, sizeof(digits), "%.17g", n);
      out += digits;
      break;
    }
    case String: quote(out, s); break;
    case Array: {
      out += '[';
      for (size_t i = 0; i < a.size(); i++) {
        if (i)
          out += ',';
        a[i].dump(out);
      }
      out += ']';
      break;
    }
    case Object: {
      out += '{';
      for (size_t i = 0; i < o.size(); i++) {
        if (i)
          out += ',';
        quote(out, o[i].first);
        out += ':';
        o[i].second.dump(out);
      }
      out += '}';
      break;
    }
  }
}
std::string Json::dump() const {
  std::string out;
  dump(out);
  return out;
}

namespace {
struct Parser {
  const char *p, *end;
  int depth = 0;

  void space() {
    while (p < end && (*p == ' ' || *p == '\n' || *p == '\t' || *p == '\r'))
      p++;
  }
  bool hex(unsigned &value) {
    if (end - p < 4)
      return false;
    value = 0;
    for (int i = 0; i < 4; i++) {
      int digit = g_ascii_xdigit_value(*p++);
      if (digit < 0)
        return false;
      value = value * 16 + (unsigned)digit;
    }
    return true;
  }
  static void append(std::string &out, unsigned c) {
    char utf8[6];
    out.append(utf8, (size_t)g_unichar_to_utf8(c, utf8));
  }
  bool string(std::string &out) {
    p++;
    while (p < end) {
      unsigned char c = (unsigned char)*p++;
      if (c == '"')
        return true;
      if (c != '\\') {
        out += (char)c;
        continue;
      }
      if (p >= end)
        return false;
      switch (*p++) {
        case 'n': out += '\n'; break;
        case 't': out += '\t'; break;
        case 'r': out += '\r'; break;
        case 'b': out += '\b'; break;
        case 'f': out += '\f'; break;
        case '/': out += '/'; break;
        case '\\': out += '\\'; break;
        case '"': out += '"'; break;
        case 'u': {
          unsigned c1;
          if (!hex(c1))
            return false;
          if (c1 >= 0xd800 && c1 < 0xdc00 && end - p >= 6 && p[0] == '\\' && p[1] == 'u') {
            const char *mark = p;
            unsigned c2;
            p += 2;
            if (!hex(c2))
              return false;
            if (c2 >= 0xdc00 && c2 < 0xe000)
              c1 = 0x10000 + ((c1 - 0xd800) << 10) + (c2 - 0xdc00);
            else
              p = mark;
          }
          append(out, c1 >= 0xd800 && c1 < 0xe000 ? 0xfffd : c1 ? c1 : 0xfffd);
          break;
        }
        default: return false;
      }
    }
    return false;
  }
  bool word(const char *literal) {
    size_t n = strlen(literal);
    if ((size_t)(end - p) < n || memcmp(p, literal, n))
      return false;
    p += n;
    return true;
  }
  bool value(Json &out) {
    space();
    if (p >= end || depth > 96)
      return false;
    switch (*p) {
      case '{': {
        p++;
        depth++;
        out.type = Json::Object;
        space();
        if (p < end && *p == '}') {
          p++;
          depth--;
          return true;
        }
        for (;;) {
          space();
          std::string key;
          if (p >= end || *p != '"' || !string(key))
            return false;
          space();
          if (p >= end || *p++ != ':')
            return false;
          Json item;
          if (!value(item))
            return false;
          out.o.emplace_back(std::move(key), std::move(item));
          space();
          if (p >= end)
            return false;
          char next = *p++;
          if (next == '}') {
            depth--;
            return true;
          }
          if (next != ',')
            return false;
        }
      }
      case '[': {
        p++;
        depth++;
        out.type = Json::Array;
        space();
        if (p < end && *p == ']') {
          p++;
          depth--;
          return true;
        }
        for (;;) {
          Json item;
          if (!value(item))
            return false;
          out.a.push_back(std::move(item));
          space();
          if (p >= end)
            return false;
          char next = *p++;
          if (next == ']') {
            depth--;
            return true;
          }
          if (next != ',')
            return false;
        }
      }
      case '"':
        out.type = Json::String;
        return string(out.s);
      case 't':
        out = Json(true);
        return word("true");
      case 'f':
        out = Json(false);
        return word("false");
      case 'n':
        out = Json();
        return word("null");
      default: {
        char digits[48];
        size_t n = 0;
        while (p < end && n < sizeof(digits) - 1 && (g_ascii_isdigit(*p) || strchr("+-.eE", *p)))
          digits[n++] = *p++;
        digits[n] = 0;
        char *stop = nullptr;
        double number = g_ascii_strtod(digits, &stop);
        if (!n || stop != digits + n)
          return false;
        out = Json(number);
        return true;
      }
    }
  }
};
}  // namespace

bool Json::parse(const char *data, size_t length, Json &out) {
  Parser parser{data, data + length};
  out = Json();
  if (!parser.value(out))
    return false;
  parser.space();
  return parser.p == parser.end;
}
