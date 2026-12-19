// moonship-hear: Whisper on this computer, for Moonship's Core.
//
// One process holds one model. The Core writes lines on its standard
// input and reads JSON lines from its standard output; nothing else is
// read or written, and it opens no file but the two models it is given.
//
//   load THREADS MODEL              {"loaded":{"backend":"metal","seconds":0.4}}
//   vad PATH                        Silero, the silence detector: {"vad":true}
//   start LANGUAGE TRANSLATE        {"started":true}        LANGUAGE "auto" or a code
//   chunk BYTES, then the bytes     16 kHz mono float32, little-endian, at most 1 MiB
//   stop                            what is left, then {"done":{...}}
//   cancel                          {"done":{"cancelled":true}}
//   file LANGUAGE TRANSLATE WAV     a whole 16-bit 16 kHz WAV, for tests
//
// A path is the last word of its line and may hold spaces.
//   quit
//
// While one talks it answers {"heard":{"settled":"…","tentative":"…"}}:
// `settled` is new text that will not change, `tentative` replaces the
// tentative text before it. Whisper does not stream, so the words that
// are not settled are heard again from the start of the last settled
// stretch about once a second. A stretch is settled when Silero (the
// silence detector) hears it end. Only stretches with speech in them are
// ever given to Whisper, which invents words over silence. Where hearing
// again takes longer than the sound itself allows, it says {"slow":true}
// once and from then on gives words only when a stretch ends.
//
// Errors: {"error":"…"}. A line it cannot read ends the process, which
// the Core takes as the helper gone.
#include "ggml-backend.h"
#include "whisper.h"

#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cctype>
#include <cstring>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace {

constexpr int RATE = WHISPER_SAMPLE_RATE;
constexpr size_t MOST_CHUNK = 1 << 20;
// A stretch longer than this is settled even without a pause.
constexpr int LONGEST = 24 * RATE;
// How much new sound comes before the words are heard again.
constexpr int AGAIN = RATE * 8 / 10;
// Silence after speech that ends a stretch.
constexpr int PAUSE = RATE * 7 / 10;
// Below this the words still being spoken are heard together, for the
// sense one gives the other.
constexpr int TOGETHER = 8 * RATE;

std::mutex lock;
std::condition_variable told;

struct Command {
  std::string line;
  std::vector<float> sound;
};

// What the reader has taken from the input and the main thread has not.
std::vector<Command> waiting;
bool ended = false;

void say(const std::string &json) {
  std::fwrite(json.data(), 1, json.size(), stdout);
  std::fputc('\n', stdout);
  std::fflush(stdout);
}

std::string quoted(const std::string &text) {
  std::string out = "\"";
  for (unsigned char c : text) {
    switch (c) {
    case '"': out += "\\\""; break;
    case '\\': out += "\\\\"; break;
    case '\n': out += "\\n"; break;
    case '\r': out += "\\r"; break;
    case '\t': out += "\\t"; break;
    default:
      if (c < 0x20) {
        char hex[8];
        std::snprintf(hex, sizeof hex, "\\u%04x", c);
        out += hex;
      } else {
        out += (char)c;
      }
    }
  }
  return out + "\"";
}

void error(const std::string &why) { say("{\"error\":" + quoted(why) + "}"); }

// The words of a line, split at single spaces; a path with a space in it
// is the last word and takes the rest.
std::vector<std::string> words(const std::string &line, size_t most) {
  std::vector<std::string> out;
  size_t at = 0;
  while (at <= line.size() && out.size() + 1 < most) {
    size_t space = line.find(' ', at);
    if (space == std::string::npos)
      break;
    out.push_back(line.substr(at, space - at));
    at = space + 1;
  }
  if (at <= line.size())
    out.push_back(line.substr(at));
  return out;
}

void read_input() {
  std::string line;
  for (int c; (c = std::fgetc(stdin)) != EOF;) {
    if (c != '\n') {
      if (line.size() > 4096)
        break;
      line += (char)c;
      continue;
    }
    Command command{line, {}};
    if (line.rfind("chunk ", 0) == 0) {
      char *end = nullptr;
      unsigned long long bytes = std::strtoull(line.c_str() + 6, &end, 10);
      if (!end || *end || bytes > MOST_CHUNK || bytes % 4)
        break;
      command.sound.resize(bytes / 4);
      if (bytes && std::fread(command.sound.data(), 1, bytes, stdin) != bytes)
        break;
    }
    line.clear();
    std::lock_guard<std::mutex> held(lock);
    waiting.push_back(std::move(command));
    told.notify_one();
  }
  std::lock_guard<std::mutex> held(lock);
  ended = true;
  told.notify_one();
}

struct Hearing {
  whisper_context *model = nullptr;
  whisper_vad_context *vad = nullptr;
  int threads = 4;
  std::string language = "auto";
  bool translate = false;
  bool on = false;
  bool slow = false;
  std::vector<float> sound;   // since the last settled stretch
  int fresh = 0;              // samples come since the words were last heard
  std::string tentative;      // as last said
  bool settled = false;       // whether anything was settled yet
  std::chrono::steady_clock::time_point began;
};

std::string decode(Hearing &h, const float *samples, int count) {
  if (count < RATE / 10)
    return "";
  whisper_full_params p = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
  p.n_threads = h.threads;
  p.translate = h.translate;
  p.language = h.language.c_str();
  p.detect_language = false;
  p.no_context = true;
  p.no_timestamps = true;
  p.single_segment = false;
  p.print_special = false;
  p.print_progress = false;
  p.print_realtime = false;
  p.print_timestamps = false;
  p.suppress_blank = true;
  p.suppress_nst = true;
  // Whisper's own window is 30 seconds; shorter sound is padded.
  if (whisper_full(h.model, p, samples, count) != 0)
    return "";
  std::string text;
  for (int i = 0, n = whisper_full_n_segments(h.model); i < n; i++) {
    const char *piece = whisper_full_get_segment_text(h.model, i);
    if (piece)
      text += piece;
  }
  size_t start = text.find_first_not_of(' ');
  return start == std::string::npos ? "" : text.substr(start);
}

// Where speech is in the sound kept: pairs of sample offsets.
std::vector<std::pair<int, int>> speech(Hearing &h) {
  std::vector<std::pair<int, int>> out;
  if (!h.vad || h.sound.size() < (size_t)(RATE / 4))
    return out;
  whisper_vad_params p = whisper_vad_default_params();
  p.min_silence_duration_ms = 500;
  p.speech_pad_ms = 60;
  whisper_vad_segments *found = whisper_vad_segments_from_samples(h.vad, p, h.sound.data(), (int)h.sound.size());
  if (!found)
    return out;
  for (int i = 0, n = whisper_vad_segments_n_segments(found); i < n; i++) {
    // Centiseconds, as whisper.cpp keeps them.
    int t0 = (int)(whisper_vad_segments_get_segment_t0(found, i) * RATE / 100);
    int t1 = (int)(whisper_vad_segments_get_segment_t1(found, i) * RATE / 100);
    t0 = t0 < 0 ? 0 : t0;
    t1 = t1 > (int)h.sound.size() ? (int)h.sound.size() : t1;
    if (t1 > t0)
      out.push_back({t0, t1});
  }
  whisper_vad_free_segments(found);
  return out;
}

void tell(Hearing &h, std::string settled, std::string tentative) {
  // Each piece goes after what came before it with a space between.
  if (!settled.empty() && h.settled)
    settled = " " + settled;
  h.settled = h.settled || !settled.empty();
  if (!tentative.empty() && h.settled)
    tentative = " " + tentative;
  if (settled.empty() && tentative == h.tentative)
    return;
  h.tentative = tentative;
  say("{\"heard\":{\"settled\":" + quoted(settled) + ",\"tentative\":" + quoted(tentative) + "}}");
}

// Settles the first `upto` samples: heard once, said, and let go.
std::string settle(Hearing &h, int upto, int from) {
  std::string text = decode(h, h.sound.data() + from, upto - from);
  h.sound.erase(h.sound.begin(), h.sound.begin() + upto);
  return text;
}

void hear(Hearing &h, bool last) {
  h.fresh = 0;
  int size = (int)h.sound.size();
  std::vector<std::pair<int, int>> found = h.vad ? speech(h) : std::vector<std::pair<int, int>>{{0, size}};
  if (found.empty()) {
    // Silence only: nothing is given to Whisper. Keep the last second, in
    // case a word begins in it.
    if (size > 3 * RATE)
      h.sound.erase(h.sound.begin(), h.sound.end() - RATE);
    tell(h, "", "");
    return;
  }
  std::string settled;
  int first = found.front().first;
  int end = found.back().second;
  if (last || size - end >= PAUSE) {
    settled = settle(h, last ? size : end, first);
    tell(h, settled, "");
    return;
  }
  if ((found.size() > 1 && size > TOGETHER) || size > LONGEST) {
    // All but the stretch still being spoken; past the longest, all but
    // the last three seconds.
    int upto = found.size() > 1 ? found[found.size() - 2].second : size - 3 * RATE;
    settled = settle(h, upto, first);
    size = (int)h.sound.size();
  }
  if (h.slow) {
    if (!settled.empty())
      tell(h, settled, "");
    return;
  }
  auto start = std::chrono::steady_clock::now();
  std::string tentative = decode(h, h.sound.data(), size);
  double took = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  tell(h, settled, tentative);
  // Hearing again must keep up with the sound, with room to spare.
  if (took > 1.5 && took > 0.6 * size / RATE) {
    h.slow = true;
    say("{\"slow\":true}");
  }
}

std::string backend() {
  for (size_t i = 0; i < ggml_backend_dev_count(); i++) {
    ggml_backend_dev_t dev = ggml_backend_dev_get(i);
    if (ggml_backend_dev_type(dev) == GGML_BACKEND_DEVICE_TYPE_GPU) {
      ggml_backend_reg_t reg = ggml_backend_dev_backend_reg(dev);
      std::string name = reg ? ggml_backend_reg_name(reg) : "";
      for (char &c : name)
        c = (char)std::tolower((unsigned char)c);
      // Metal names its registry "MTL".
      return name.rfind("mtl", 0) == 0 || name.rfind("metal", 0) == 0 ? "metal"
             : name.rfind("vulkan", 0) == 0                          ? "vulkan"
                                                                     : "gpu";
    }
  }
  return "cpu";
}

void load(Hearing &h, const std::vector<std::string> &w) {
  if (w.size() != 3) {
    error("load THREADS MODEL");
    return;
  }
  if (h.model)
    whisper_free(h.model);
  h.model = nullptr;
  int threads = std::atoi(w[1].c_str());
  h.threads = threads > 0 && threads <= 64 ? threads : 4;
  auto start = std::chrono::steady_clock::now();
  whisper_context_params cp = whisper_context_default_params();
  cp.use_gpu = true;
  cp.flash_attn = true;
  h.model = whisper_init_from_file_with_params(w[2].c_str(), cp);
  if (!h.model) {
    error("The model could not be read.");
    return;
  }
  double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  char line[160];
  std::snprintf(line, sizeof line, "{\"loaded\":{\"backend\":\"%s\",\"seconds\":%.2f}}", backend().c_str(), seconds);
  say(line);
}

void silence(Hearing &h, const std::string &path) {
  if (h.vad)
    whisper_vad_free(h.vad);
  whisper_vad_context_params vp = whisper_vad_default_context_params();
  vp.n_threads = h.threads;
  // Silero is small: the processor is quicker than a round to the GPU.
  vp.use_gpu = false;
  h.vad = whisper_vad_init_from_file_with_params(path.c_str(), vp);
  if (!h.vad) {
    error("The silence detector could not be read.");
    return;
  }
  say("{\"vad\":true}");
}

bool language_known(const std::string &code) {
  return code == "auto" || whisper_lang_id(code.c_str()) >= 0;
}

void begin(Hearing &h, const std::string &language, const std::string &translate) {
  h.language = language;
  h.translate = translate == "1";
  h.sound.clear();
  h.fresh = 0;
  h.tentative.clear();
  h.settled = false;
  h.slow = false;
  h.on = true;
  h.began = std::chrono::steady_clock::now();
  if (h.vad)
    whisper_vad_reset_state(h.vad);
}

void finish(Hearing &h, bool cancelled) {
  if (!h.on)
    return;
  if (!cancelled && !h.sound.empty())
    hear(h, true);
  h.on = false;
  h.sound.clear();
  double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - h.began).count();
  char line[120];
  std::snprintf(line, sizeof line, "{\"done\":{\"cancelled\":%s,\"seconds\":%.2f}}", cancelled ? "true" : "false", seconds);
  say(line);
}

// A 16-bit PCM WAV of one channel at 16 kHz, as whisper.cpp's sample is.
bool wav(const std::string &path, std::vector<float> &out) {
  FILE *f = std::fopen(path.c_str(), "rb");
  if (!f)
    return false;
  std::vector<unsigned char> bytes;
  unsigned char buffer[65536];
  for (size_t n; (n = std::fread(buffer, 1, sizeof buffer, f)) > 0;) {
    bytes.insert(bytes.end(), buffer, buffer + n);
    if (bytes.size() > (size_t)600 * RATE * 2)
      break;
  }
  std::fclose(f);
  auto u16 = [&](size_t at) { return (unsigned)bytes[at] | (unsigned)bytes[at + 1] << 8; };
  auto u32 = [&](size_t at) { return u16(at) | u16(at + 2) << 16; };
  if (bytes.size() < 12 || std::memcmp(bytes.data(), "RIFF", 4) || std::memcmp(bytes.data() + 8, "WAVE", 4))
    return false;
  bool shaped = false;
  for (size_t at = 12; at + 8 <= bytes.size();) {
    size_t size = u32(at + 4), body = at + 8;
    if (body + size > bytes.size())
      size = bytes.size() - body;
    if (!std::memcmp(bytes.data() + at, "fmt ", 4) && size >= 16)
      shaped = u16(body) == 1 && u16(body + 2) == 1 && u32(body + 4) == RATE && u16(body + 14) == 16;
    if (!std::memcmp(bytes.data() + at, "data", 4) && shaped) {
      for (size_t i = body; i + 1 < body + size; i += 2)
        out.push_back((int16_t)u16(i) / 32768.0f);
      return true;
    }
    at = body + size + (size & 1);
  }
  return false;
}

// Each model is let go before the process ends: Metal's own cleanup at
// exit stops the process when a model still holds its buffers.
int close(Hearing &h) {
  if (h.vad)
    whisper_vad_free(h.vad);
  if (h.model)
    whisper_free(h.model);
  h.vad = nullptr;
  h.model = nullptr;
  std::fflush(stdout);
  // The reader may be waiting on standard input, holding its lock: an
  // ordinary exit would wait for that lock to flush it, for ever on glibc.
  std::_Exit(0);
}

} // namespace

int main() {
  // Whisper's own log goes to standard error, which the Core keeps out
  // of the way; standard output is only for the lines above.
  whisper_log_set([](enum ggml_log_level, const char *, void *) {}, nullptr);
  std::thread reader(read_input);
  reader.detach();
  Hearing h;
  for (;;) {
    std::vector<Command> now;
    {
      std::unique_lock<std::mutex> held(lock);
      told.wait(held, [] { return !waiting.empty() || ended; });
      if (waiting.empty() && ended)
        break;
      now.swap(waiting);
    }
    bool sounded = false;
    for (Command &c : now) {
      std::vector<std::string> w = words(c.line, 4);
      const std::string &op = w.empty() ? c.line : w[0];
      if (op == "chunk") {
        if (h.on) {
          h.sound.insert(h.sound.end(), c.sound.begin(), c.sound.end());
          h.fresh += (int)c.sound.size();
          sounded = true;
        }
      } else if (op == "load") {
        load(h, words(c.line, 3));
      } else if (op == "vad" && w.size() >= 2) {
        silence(h, c.line.substr(4));
      } else if (op == "start" && w.size() == 3) {
        if (!h.model)
          error("No model is loaded.");
        else if (!language_known(w[1]))
          error("Whisper does not know that language.");
        else {
          begin(h, w[1], w[2]);
          say("{\"started\":true}");
        }
      } else if (op == "stop" || op == "cancel") {
        finish(h, op == "cancel");
        sounded = false;
      } else if (op == "file" && w.size() == 4) {
        std::vector<float> samples;
        if (!h.model)
          error("No model is loaded.");
        else if (!language_known(w[1]))
          error("Whisper does not know that language.");
        else if (!wav(w[3], samples))
          error("Only a WAV of 16-bit sound at 16 kHz on one channel can be read.");
        else {
          begin(h, w[1], w[2]);
          h.sound = samples;
          finish(h, false);
        }
      } else if (op == "quit") {
        return close(h);
      } else {
        error("Not a command: " + op.substr(0, 40));
      }
    }
    if (sounded && h.on && h.fresh >= AGAIN)
      hear(h, false);
  }
  return close(h);
}
