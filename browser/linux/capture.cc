// A capture has one owner and no idle timer. Its pixels are the frames
// Chromium already painted for the pane, so nothing is rendered twice.
// User drafts stay local until an explicit, revision-specific share.
#include "page.h"
#include "../Markup.h"

#include <algorithm>
#include <atomic>
#include <cerrno>
#include <cmath>
#include <csignal>
#include <cstring>
#include <fcntl.h>
#include <poll.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

namespace {
const size_t kLimit = 32u * 1024 * 1024;

// ---- Images -------------------------------------------------------------

cairo_status_t appendPNG(void *closure, const unsigned char *data, unsigned length) {
  auto *out = (std::string *)closure;
  if (out->size() + length > 2 * kLimit)
    return CAIRO_STATUS_WRITE_ERROR;
  out->append((const char *)data, length);
  return CAIRO_STATUS_SUCCESS;
}
struct Reader {
  const std::string *png;
  size_t at;
};
cairo_status_t readPNG(void *closure, unsigned char *data, unsigned length) {
  auto *reader = (Reader *)closure;
  if (reader->at + length > reader->png->size())
    return CAIRO_STATUS_READ_ERROR;
  memcpy(data, reader->png->data() + reader->at, length);
  reader->at += length;
  return CAIRO_STATUS_SUCCESS;
}
cairo_surface_t *decodePNG(const std::string &png) {
  Reader reader{&png, 0};
  cairo_surface_t *image = cairo_image_surface_create_from_png_stream(readPNG, &reader);
  if (cairo_surface_status(image) != CAIRO_STATUS_SUCCESS) {
    cairo_surface_destroy(image);
    return nullptr;
  }
  return image;
}
// A page relies on the browser's white canvas behind it.
cairo_surface_t *flatten(cairo_surface_t *source, int width, int height) {
  cairo_surface_t *flat = cairo_image_surface_create(CAIRO_FORMAT_RGB24, width, height);
  cairo_t *cr = cairo_create(flat);
  cairo_set_source_rgb(cr, 1, 1, 1);
  cairo_paint(cr);
  cairo_set_source_surface(cr, source, 0, 0);
  cairo_paint(cr);
  cairo_destroy(cr);
  return flat;
}
bool encodePNG(cairo_surface_t *surface, std::string &out) {
  out.clear();
  return cairo_surface_status(surface) == CAIRO_STATUS_SUCCESS &&
         cairo_surface_write_to_png_stream(surface, appendPNG, &out) == CAIRO_STATUS_SUCCESS &&
         !out.empty();
}
// The frame is BGRA with its alpha already applied, which is Cairo's own.
std::string framePNG(GBytes *pixels, int width, int height) {
  gsize size = 0;
  auto *data = (unsigned char *)g_bytes_get_data(pixels, &size);
  std::string out;
  if (!data || width < 1 || height < 1 || size < (gsize)width * height * 4)
    return out;
  cairo_surface_t *image =
      cairo_image_surface_create_for_data(data, CAIRO_FORMAT_ARGB32, width, height, width * 4);
  cairo_surface_t *flat = flatten(image, width, height);
  if (!encodePNG(flat, out))
    out.clear();
  cairo_surface_destroy(flat);
  cairo_surface_destroy(image);
  return out;
}
} // namespace

bool flattenPNG(const std::string &png, std::string &out) {
  cairo_surface_t *image = decodePNG(png);
  if (!image)
    return false;
  cairo_surface_t *flat = flatten(image, cairo_image_surface_get_width(image),
                                  cairo_image_surface_get_height(image));
  bool ok = encodePNG(flat, out);
  cairo_surface_destroy(flat);
  cairo_surface_destroy(image);
  return ok;
}

// ---- The recorder -------------------------------------------------------

namespace {
// Only pixels Chromium painted for the page can reach the encoder. One
// thread owns the encoder's pipe. It keeps the newest frame and nothing
// else, so a slow encoder drops frames and never grows a queue.
struct Movie {
  GMutex lock;
  GCond wake;
  GThread *thread = nullptr;
  GBytes *latest = nullptr, *poster = nullptr;
  int width = 0, height = 0, posterWidth = 0, posterHeight = 0;
  unsigned long serial = 0;
  std::atomic<bool> cancel{false};
  bool finishing = false;
  double duration = 0;
  std::string program, codec, folder, file;
  std::function<void(const std::string &)> finished;

  Movie() {
    g_mutex_init(&lock);
    g_cond_init(&wake);
  }
  ~Movie() {
    cancel = true;
    g_mutex_lock(&lock);
    g_cond_broadcast(&wake);
    g_mutex_unlock(&lock);
    if (thread)
      g_thread_join(thread);
    g_clear_pointer(&latest, g_bytes_unref);
    g_clear_pointer(&poster, g_bytes_unref);
    if (!file.empty())
      unlink(file.c_str());
    if (!folder.empty())
      rmdir(folder.c_str());
    g_mutex_clear(&lock);
    g_cond_clear(&wake);
  }
  void frame(GBytes *pixels, int w, int h) {
    if (!pixels || w < 1 || h < 1)
      return;
    g_mutex_lock(&lock);
    GBytes *old = latest;
    latest = g_bytes_ref(pixels);
    width = w;
    height = h;
    serial++;
    g_cond_broadcast(&wake);
    g_mutex_unlock(&lock);
    if (old)
      g_bytes_unref(old);
  }
  void finish(double seconds, std::function<void(const std::string &)> done) {
    g_mutex_lock(&lock);
    finishing = true;
    duration = seconds;
    finished = std::move(done);
    g_cond_broadcast(&wake);
    g_mutex_unlock(&lock);
  }
};

const int kRate = 12, kFrames = 60 * kRate;

void fit(cairo_surface_t *canvas, int W, int H, GBytes *frame, int w, int h) {
  gsize size = 0;
  auto *data = (unsigned char *)g_bytes_get_data(frame, &size);
  cairo_t *cr = cairo_create(canvas);
  cairo_set_operator(cr, CAIRO_OPERATOR_SOURCE);
  cairo_set_source_rgb(cr, 0, 0, 0);
  cairo_paint(cr);
  if (data && size >= (gsize)w * h * 4) {
    double scale = MIN((double)W / w, (double)H / h);
    double pw = w * scale, ph = h * scale, px = (W - pw) / 2, py = (H - ph) / 2;
    cairo_set_source_rgb(cr, 1, 1, 1);
    cairo_rectangle(cr, px, py, pw, ph);
    cairo_fill(cr);
    cairo_surface_t *image =
        cairo_image_surface_create_for_data(data, CAIRO_FORMAT_ARGB32, w, h, w * 4);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
    cairo_translate(cr, px, py);
    cairo_scale(cr, scale, scale);
    cairo_set_source_surface(cr, image, 0, 0);
    cairo_pattern_set_filter(cairo_get_source(cr),
                             scale == 1 ? CAIRO_FILTER_NEAREST : CAIRO_FILTER_BILINEAR);
    cairo_rectangle(cr, 0, 0, w, h);
    cairo_fill(cr);
    cairo_surface_destroy(image);
  }
  cairo_destroy(cr);
  cairo_surface_flush(canvas);
}
bool writeAll(Movie *m, int fd, const unsigned char *data, size_t length) {
  gint64 limit = g_get_monotonic_time() + 15 * G_USEC_PER_SEC;
  while (length) {
    if (m->cancel.load() || g_get_monotonic_time() > limit)
      return false;
    struct pollfd ready = {fd, POLLOUT, 0};
    int n = poll(&ready, 1, 50);
    if (n < 0 && errno != EINTR)
      return false;
    if (n <= 0)
      continue;
    ssize_t wrote = write(fd, data, length);
    if (wrote < 0) {
      if (errno == EAGAIN || errno == EINTR)
        continue;
      return false;
    }
    data += wrote;
    length -= wrote;
  }
  return true;
}
// Only this thread signals or collects the encoder, so its process id is
// never one the kernel has handed to something else.
bool collect(Movie *m, GPid pid, bool wanted) {
  if (!wanted)
    kill(pid, SIGKILL);
  gint64 limit = g_get_monotonic_time() + 30 * G_USEC_PER_SEC;
  int status = 0;
  for (;;) {
    pid_t got = waitpid(pid, &status, WNOHANG);
    if (got == pid)
      break;
    if (got < 0 && errno != EINTR)
      return false;
    if (wanted && (m->cancel.load() || g_get_monotonic_time() > limit)) {
      kill(pid, SIGKILL);
      wanted = false;
    }
    g_usleep(10000);
  }
  return wanted && WIFEXITED(status) && WEXITSTATUS(status) == 0;
}
int startEncoder(Movie *m, int W, int H, GPid *pid) {
  const char *base = browserIsolated() ? g_getenv("MOONSHIP_RUNTIME_DIR") : g_get_user_runtime_dir();
  if (!base || !g_path_is_absolute(base))
    base = g_get_tmp_dir();
  char *folder = g_build_filename(base, "moonship-capture-XXXXXX", nullptr);
  if (!g_mkdtemp_full(folder, 0700)) {
    g_free(folder);
    return -1;
  }
  m->folder = folder;
  m->file = m->folder + "/Capture.mp4";
  g_free(folder);
  std::string size = std::to_string(W) + "x" + std::to_string(H);
  std::vector<const char *> args = {m->program.c_str(), "-hide_banner", "-loglevel", "error",
                                    "-nostats", "-y", "-f", "rawvideo", "-pix_fmt", "bgr0",
                                    "-video_size", size.c_str(), "-framerate", "12", "-i",
                                    "pipe:0", "-an", "-threads", "2", "-c:v", m->codec.c_str()};
  if (m->codec == "libx264")
    args.insert(args.end(), {"-preset", "veryfast", "-maxrate", "3M", "-bufsize", "6M"});
  args.insert(args.end(), {"-pix_fmt", "yuv420p", "-b:v", "3M", "-g", "24", "-movflags",
                           "+faststart", "-f", "mp4", m->file.c_str(), nullptr});
  int input = -1;
  if (!g_spawn_async_with_pipes(
          m->folder.c_str(), (gchar **)args.data(), nullptr,
          (GSpawnFlags)(G_SPAWN_DO_NOT_REAP_CHILD | G_SPAWN_STDOUT_TO_DEV_NULL |
                        G_SPAWN_STDERR_TO_DEV_NULL),
          nullptr, nullptr, pid, &input, nullptr, nullptr, nullptr))
    return -1;
  fcntl(input, F_SETFL, fcntl(input, F_GETFL) | O_NONBLOCK);
  return input;
}
struct Delivery {
  std::function<void(const std::string &)> done;
  std::string data;
};
gpointer encode(gpointer raw) {
  Movie *m = (Movie *)raw;
  // A closed pipe is an error to report, never a signal to this process.
  sigset_t pipe;
  sigemptyset(&pipe);
  sigaddset(&pipe, SIGPIPE);
  pthread_sigmask(SIG_BLOCK, &pipe, nullptr);
  cairo_surface_t *canvas = nullptr;
  int W = 0, H = 0, fd = -1;
  GPid pid = 0;
  unsigned long drawn = 0;
  long written = 0;
  gint64 began = 0, patience = 0;
  bool ok = true;
  g_mutex_lock(&m->lock);
  for (;;) {
    if (m->cancel.load()) {
      ok = false;
      break;
    }
    long target = 1;
    if (m->finishing)
      target = CLAMP((long)ceil(m->duration * kRate), 1L, (long)kFrames);
    else if (began)
      target = MIN((long)kFrames,
                   (long)((g_get_monotonic_time() - began) * kRate / G_USEC_PER_SEC) + 1);
    if (written >= target) {
      if (m->finishing)
        break;
      if (written >= kFrames)
        g_cond_wait(&m->wake, &m->lock);
      else
        g_cond_wait_until(&m->wake, &m->lock, began + written * G_USEC_PER_SEC / kRate);
      continue;
    }
    if (!m->latest) {
      // A clip stopped at once still waits a moment for its first frame.
      if (m->finishing) {
        if (!patience)
          patience = g_get_monotonic_time() + 2 * G_USEC_PER_SEC;
        if (g_get_monotonic_time() >= patience) {
          ok = false;
          break;
        }
        g_cond_wait_until(&m->wake, &m->lock, patience);
      } else
        g_cond_wait(&m->wake, &m->lock);
      continue;
    }
    GBytes *frame = g_bytes_ref(m->latest);
    int w = m->width, h = m->height;
    unsigned long serial = m->serial;
    g_mutex_unlock(&m->lock);
    if (!canvas) {
      double scale = MIN(1.0, 1920.0 / MAX(w, h));
      W = MAX(16, 2 * (int)round(w * scale / 2));
      H = MAX(16, 2 * (int)round(h * scale / 2));
      canvas = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, W, H);
      ok = cairo_surface_status(canvas) == CAIRO_STATUS_SUCCESS &&
           cairo_image_surface_get_stride(canvas) == W * 4;
      if (ok)
        fd = startEncoder(m, W, H, &pid);
      ok = ok && fd >= 0;
      began = g_get_monotonic_time();
    }
    if (ok && serial != drawn) {
      fit(canvas, W, H, frame, w, h);
      drawn = serial;
    }
    g_bytes_unref(frame);
    if (ok)
      ok = writeAll(m, fd, cairo_image_surface_get_data(canvas), (size_t)W * H * 4);
    g_mutex_lock(&m->lock);
    if (!ok)
      break;
    if (!written) {
      m->poster = g_bytes_new(cairo_image_surface_get_data(canvas), (gsize)W * H * 4);
      m->posterWidth = W;
      m->posterHeight = H;
    }
    written++;
  }
  bool complete = ok && written > 0;
  g_mutex_unlock(&m->lock);
  if (fd >= 0)
    close(fd);
  if (pid)
    complete = collect(m, pid, complete) && complete;
  std::string data;
  struct stat info;
  if (complete && !m->cancel.load() && !stat(m->file.c_str(), &info) && S_ISREG(info.st_mode) &&
      info.st_size > 0 && (size_t)info.st_size <= kLimit) {
    gchar *bytes = nullptr;
    gsize length = 0;
    if (g_file_get_contents(m->file.c_str(), &bytes, &length, nullptr))
      data.assign(bytes, length);
    g_free(bytes);
  }
  if (canvas)
    cairo_surface_destroy(canvas);
  g_mutex_lock(&m->lock);
  auto finished = std::move(m->finished);
  m->finished = nullptr;
  bool wanted = m->finishing && !m->cancel.load();
  g_mutex_unlock(&m->lock);
  if (finished && wanted)
    g_main_context_invoke_full(
        nullptr, G_PRIORITY_DEFAULT,
        [](gpointer raw) -> gboolean {
          auto *delivery = (Delivery *)raw;
          delivery->done(delivery->data);
          return G_SOURCE_REMOVE;
        },
        new Delivery{std::move(finished), std::move(data)},
        [](gpointer raw) { delete (Delivery *)raw; });
  return nullptr;
}

// The system's ffmpeg encodes. Moonship ships no codec of its own.
std::shared_ptr<Movie> newMovie() {
  static std::string program, codec;
  if (program.empty() || codec.empty()) {
    gchar *found = g_find_program_in_path("ffmpeg");
    program = found && g_path_is_absolute(found) ? found : "";
    g_free(found);
    codec.clear();
    if (!program.empty()) {
      const char *args[] = {program.c_str(), "-hide_banner", "-encoders", nullptr};
      gchar *listed = nullptr;
      if (g_spawn_sync(nullptr, (gchar **)args, nullptr, G_SPAWN_STDERR_TO_DEV_NULL, nullptr,
                       nullptr, &listed, nullptr, nullptr, nullptr) &&
          listed) {
        if (strstr(listed, " libx264 "))
          codec = "libx264";
        else if (strstr(listed, " libopenh264 "))
          codec = "libopenh264";
      }
      g_free(listed);
    }
  }
  if (program.empty() || codec.empty())
    return nullptr;
  auto movie = std::make_shared<Movie>();
  movie->program = program;
  movie->codec = codec;
  movie->thread = g_thread_new("moonship-capture", encode, movie.get());
  return movie;
}
} // namespace

// ---- The capture --------------------------------------------------------

namespace {
struct Review;
}
struct Capture {
  Page *page = nullptr;
  bool recording = false, busy = false, byAgent = false, stopping = false;
  bool waitingForFrame = false;
  unsigned frameTimeout = 0;
  unsigned long generation = 0;
  long seconds = 0;
  double start = 0, end = 0;
  std::shared_ptr<Movie> encoder;
  std::unique_ptr<Review> review;
  Json feedback;
  std::string attachment, agentClip, failure, address;
  unsigned clipOwner = 0, recorder = 0;
  Response waiting;

  Capture();
  ~Capture();
  P owner() { return page->shared_from_this(); }
  void reset(const std::string &error);
  void revoke();
  void hide();
  void fail(const std::string &reason);
  void present(const std::string &data, int width, int height);
  void finish();
  void stop();
  void takeStill();
  void requestStill();
  std::string begin(bool video, bool agent);
  void perform(const std::string &op);
  void publish(const std::string &data, Json details);
  void agent(const std::vector<std::string> &args, unsigned caller, Response reply);
};

namespace {
Capture *captureOf(const std::weak_ptr<Page> &weak, unsigned long generation) {
  P page = weak.lock();
  Capture *capture = page ? page->capture.get() : nullptr;
  return capture && capture->generation == generation ? capture : nullptr;
}
bool windowShown() {
  GtkWindow *window = browserWindow();
  if (!window || !gtk_widget_get_mapped(GTK_WIDGET(window)))
    return false;
  GdkSurface *surface = gtk_native_get_surface(GTK_NATIVE(window));
  return !(surface && GDK_IS_TOPLEVEL(surface) &&
           (gdk_toplevel_get_state(GDK_TOPLEVEL(surface)) & GDK_TOPLEVEL_STATE_MINIMIZED));
}

// ---- The review ---------------------------------------------------------

// Both the preview and the export draw the same vector paths in image
// coordinates. Resizing the window never moves a mark relative to the page.
typedef std::pair<double, double> Point;
struct Review {
  Capture *capture;
  std::string data;
  std::shared_ptr<Movie> video;
  int width = 0, height = 0, tool = 0;
  // Undo and redo only move this boundary. A new stroke replaces the suffix.
  size_t applied = 0, published = 0;
  std::vector<std::vector<Point>> strokes;
  std::vector<int> tools;
  bool drawing = false, visible = false, deferred = false;
  std::string note;
  cairo_surface_t *image = nullptr;
  GtkWidget *window = nullptr, *canvas = nullptr, *status = nullptr, *text = nullptr,
            *share = nullptr, *prompt = nullptr, *unshare = nullptr, *discard = nullptr,
            *undo = nullptr, *redo = nullptr, *hint = nullptr, *preview = nullptr;
  double startX = 0, startY = 0;
  std::shared_ptr<bool> alive = std::make_shared<bool>(true);

  Review(Capture *owner, const std::string &bytes, std::shared_ptr<Movie> movie, int w, int h)
      : capture(owner), data(bytes), video(std::move(movie)), width(w), height(h) {}
  ~Review() {
    *alive = false;
    hide();
  }

  cairo_surface_t *surface() {
    if (!image && !video)
      image = decodePNG(data);
    return image;
  }
  void redraw() {
    if (canvas)
      gtk_widget_queue_draw(canvas);
    if (undo)
      gtk_widget_set_sensitive(undo, !drawing && applied > 0);
    if (redo)
      gtk_widget_set_sensitive(redo, !drawing && applied < strokes.size());
    if (hint)
      gtk_label_set_text(GTK_LABEL(hint),
                         applied >= 100 ? "100 marks · Undo to add more" : markHints[tool]);
  }
  void interrupt() {
    // Keep the last visible geometry if the gesture was cancelled.
    drawing = false;
    redraw();
  }
  // Positions are in the image's own pixels.
  void down(double x, double y) {
    if (applied >= 100)
      return;
    if (canvas)
      gtk_widget_grab_focus(canvas);
    if (published > applied)
      published = SIZE_MAX;
    strokes.resize(applied);
    tools.resize(applied);
    drawing = true;
    strokes.push_back({Point(x, y)});
    tools.push_back(tool);
    applied++;
    update();
    redraw();
  }
  void drag(double x, double y) {
    if (!drawing)
      return;
    auto &points = strokes.back();
    int kind = tools.back();
    if (kind == MarkPin)
      points[0] = Point(x, y);
    else if (kind != MarkPen && points.size() > 1)
      points[1] = Point(x, y);
    else if (points.size() < 4096)
      points.push_back(Point(x, y));
    redraw();
  }
  void up(double x, double y) {
    if (!drawing)
      return;
    drag(x, y);
    drawing = false;
    Point a = strokes.back().front(), b = strokes.back().back();
    if ((tools.back() == MarkBox || tools.back() == MarkArrow) &&
        hypot(a.first - b.first, a.second - b.second) < 3)
      tools.back() = MarkPin;
    redraw();
  }
  void history(bool forward) {
    if (drawing || (forward ? applied >= strokes.size() : applied == 0))
      return;
    if (forward)
      applied++;
    else
      applied--;
    if (canvas)
      gtk_widget_grab_focus(canvas);
    update();
    redraw();
  }
  bool historyKey(guint keyval, unsigned held) {
    if (video || gdk_keyval_to_lower(keyval) != 'z' ||
        (held != GDK_CONTROL_MASK && held != (GDK_CONTROL_MASK | GDK_SHIFT_MASK)) ||
        (text && gtk_widget_has_focus(text)))
      return false;
    history(held & GDK_SHIFT_MASK);
    return true;
  }
  Json regions() {
    Json list = Json::array();
    int pin = 0;
    for (size_t i = 0; i < applied; i++) {
      auto &points = strokes[i];
      double x = points[0].first, y = points[0].second, right = x, bottom = y;
      for (auto &p : points) {
        x = MIN(x, p.first);
        y = MIN(y, p.second);
        right = MAX(right, p.first);
        bottom = MAX(bottom, p.second);
      }
      int kind = tools[i];
      if (kind == MarkCover) {
        CoveredArea area = coveredArea(x, y, right, bottom, width, height);
        x = area.x;
        y = area.y;
        right = x + area.width;
        bottom = y + area.height;
      }
      Json entry = Json::object();
      entry.set("shape", markNames[kind]);
      entry.set("x", x);
      entry.set("y", y);
      entry.set("width", right - x);
      entry.set("height", bottom - y);
      if (kind == MarkPin)
        entry.set("number", ++pin);
      if (kind == MarkArrow) {
        Json tip = Json::array();
        tip.push(points.back().first);
        tip.push(points.back().second);
        entry.set("tip", tip);
      }
      list.push(entry);
    }
    return list;
  }
  void paint(cairo_t *cr) {
    cairo_surface_t *source = surface();
    cairo_save(cr);
    cairo_rectangle(cr, 0, 0, width, height);
    cairo_clip(cr);
    cairo_set_source_rgb(cr, 1, 1, 1);
    cairo_paint(cr);
    if (source) {
      cairo_set_source_surface(cr, source, 0, 0);
      cairo_paint(cr);
    }
    double unit = MAX(1.0, MAX(width, height) / 950.0);
    int pin = 0;
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
    for (size_t i = 0; i < applied; i++) {
      auto &points = strokes[i];
      Point a = points.front(), b = points.back();
      int kind = tools[i];
      cairo_new_path(cr);
      if (kind == MarkCover) {
        CoveredArea area = coveredArea(a.first, a.second, b.first, b.second, width, height);
        cairo_set_source_rgb(cr, 0, 0, 0);
        cairo_rectangle(cr, area.x, area.y, area.width, area.height);
        cairo_fill(cr);
        continue;
      }
      if (kind == MarkPin) {
        cairo_arc(cr, a.first, a.second, 12 * unit, 0, 2 * G_PI);
        cairo_set_line_width(cr, 3 * unit);
        cairo_set_source_rgb(cr, 1, 1, 1);
        cairo_stroke_preserve(cr);
        cairo_set_source_rgb(cr, 0.9, 0.08, 0.19);
        cairo_fill(cr);
        std::string number = std::to_string(++pin);
        PangoLayout *layout = pango_cairo_create_layout(cr);
        PangoFontDescription *font = pango_font_description_from_string("Sans Bold");
        pango_font_description_set_absolute_size(font, 12 * unit * PANGO_SCALE);
        pango_layout_set_font_description(layout, font);
        pango_font_description_free(font);
        pango_layout_set_text(layout, number.c_str(), -1);
        PangoRectangle ink;
        pango_layout_get_pixel_extents(layout, nullptr, &ink);
        cairo_set_source_rgb(cr, 1, 1, 1);
        cairo_move_to(cr, a.first - ink.width / 2.0 - ink.x, a.second - ink.height / 2.0 - ink.y);
        pango_cairo_show_layout(cr, layout);
        g_object_unref(layout);
        continue;
      }
      if (kind == MarkBox) {
        double x = MIN(a.first, b.first), y = MIN(a.second, b.second);
        double w = fabs(a.first - b.first), h = fabs(a.second - b.second);
        double r = MIN(3 * unit, MIN(w, h) / 2);
        cairo_new_sub_path(cr);
        cairo_arc(cr, x + w - r, y + r, r, -G_PI / 2, 0);
        cairo_arc(cr, x + w - r, y + h - r, r, 0, G_PI / 2);
        cairo_arc(cr, x + r, y + h - r, r, G_PI / 2, G_PI);
        cairo_arc(cr, x + r, y + r, r, G_PI, 3 * G_PI / 2);
        cairo_close_path(cr);
      } else {
        cairo_move_to(cr, a.first, a.second);
        for (auto &p : points)
          cairo_line_to(cr, p.first, p.second);
        if (kind == MarkArrow) {
          double angle = atan2(b.second - a.second, b.first - a.first);
          double length = MIN(hypot(b.second - a.second, b.first - a.first) * 0.45, 16 * unit);
          for (int dir = -1; dir <= 1; dir += 2) {
            cairo_move_to(cr, b.first, b.second);
            cairo_line_to(cr, b.first - length * cos(angle + dir * 0.48),
                          b.second - length * sin(angle + dir * 0.48));
          }
        }
      }
      cairo_set_line_width(cr, 5 * unit);
      cairo_set_source_rgba(cr, 1, 1, 1, 0.86);
      cairo_stroke_preserve(cr);
      cairo_set_line_width(cr, 3 * unit);
      cairo_set_source_rgb(cr, 0.9, 0.08, 0.19);
      cairo_stroke(cr);
    }
    cairo_restore(cr);
  }
  std::string png() {
    std::string out;
    if (width < 1 || height < 1 || !surface())
      return out;
    cairo_surface_t *flat = cairo_image_surface_create(CAIRO_FORMAT_RGB24, width, height);
    cairo_t *cr = cairo_create(flat);
    paint(cr);
    bool ok = cairo_status(cr) == CAIRO_STATUS_SUCCESS;
    cairo_destroy(cr);
    if (!ok || !encodePNG(flat, out))
      out.clear();
    cairo_surface_destroy(flat);
    return out;
  }
  void say(const std::string &words, bool accent = false) {
    if (!status)
      return;
    char *escaped = g_markup_escape_text(words.c_str(), -1);
    std::string markup = accent ? std::string("<b>") + escaped + "</b>"
                                : std::string("<span alpha=\"85%\">") + escaped + "</span>";
    gtk_label_set_markup(GTK_LABEL(status), markup.c_str());
    g_free(escaped);
  }
  bool hasCover() const {
    auto end = tools.begin() + applied;
    return std::find(tools.begin(), end, MarkCover) != end;
  }
  bool shared() { return !capture->feedback.isNull(); }
  bool pendingEdits() {
    return shared() && (applied != published || noteText() != capture->feedback["note"].str());
  }
  void update() {
    bool on = shared(), pending = pendingEdits();
    if (pending)
      say("Agents still see the previous version. Choose Update Share or Revoke.", true);
    else if (hasCover())
      say(on ? "Shared with all agents without the URL. The live tab is still accessible."
             : "Draft  ·  All agents will see the image and note. Cover leaves the live tab "
               "accessible.");
    else
      say(on ? "Shared with all Moonship agents"
             : "Draft  ·  Share the capture, URL and note with all Moonship agents");
    if (!share)
      return;
    gtk_button_set_label(GTK_BUTTON(share), on ? "Update Share" : "Share with Agents");
    gtk_widget_set_sensitive(share, !on || pending);
    gtk_widget_set_visible(prompt, on && !pending);
    gtk_widget_set_visible(unshare, on);
    gtk_button_set_label(GTK_BUTTON(discard), pending ? "Hide" : on ? "Done" : "Discard");
    gtk_widget_set_tooltip_text(
        discard, pending ? "Keep this draft for later. The previous version stays shared."
                 : on    ? "Keep the shared version and close the editor."
                         : "Delete this draft");
  }
  std::string noteText() {
    if (text) {
      GtkTextBuffer *buffer = gtk_text_view_get_buffer(GTK_TEXT_VIEW(text));
      GtkTextIter from, to;
      gtk_text_buffer_get_bounds(buffer, &from, &to);
      char *typed = gtk_text_buffer_get_text(buffer, &from, &to, FALSE);
      note = typed ? typed : "";
      g_free(typed);
    }
    return note;
  }
  std::string attachment() {
    if (drawing) {
      say("Finish drawing before exporting.");
      return {};
    }
    std::string out = applied ? png() : data;
    if (out.empty() || out.size() > kLimit) {
      say("Could not export this capture. Try a smaller viewport.");
      out.clear();
    }
    return out;
  }
  void shareNow() {
    if (shared() && !pendingEdits())
      return;
    std::string words = noteText();
    if (g_utf8_strlen(words.c_str(), -1) > 8192) {
      say("Shorten the note to 8,192 characters or fewer.");
      return;
    }
    std::string bytes = attachment();
    if (bytes.empty())
      return;
    Json details = Json::object();
    details.set("kind", video ? "mp4" : "png");
    details.set("note", words);
    if (!video) {
      details.set("width", width);
      details.set("height", height);
      details.set("regions", regions());
    }
    published = applied;
    capture->publish(bytes, details);
  }
  void copyRequest() {
    if (!shared() || pendingEdits())
      return;
    const Json &feedback = capture->feedback;
    std::string page = std::to_string(capture->page->number), id = feedback["id"].str(),
                kind = feedback["kind"].str();
    std::string request =
        "Review my shared " + kind + " and note using `moonship browser feedback " + page +
        "`, then fetch the attachment with `moonship browser attachment " + page + " " + id +
        " ./moonship-" + id + "." + kind + "`. " +
        (hasCover() ? "Respect the covered areas. Do not look up the hidden details."
                    : "Check the live page before making changes.");
    gdk_clipboard_set_text(gdk_display_get_clipboard(gdk_display_get_default()), request.c_str());
    say("Request copied  ·  Paste it into your agent conversation");
  }
  void exportStatus(const std::string &result) {
    bool pending = pendingEdits();
    say(pending ? result + "  ·  Agents still see the previous version." : result, pending);
  }
  void copyImage() {
    std::string bytes = attachment();
    if (bytes.empty())
      return;
    GBytes *png = g_bytes_new(bytes.data(), bytes.size());
    GdkTexture *texture = gdk_texture_new_from_bytes(png, nullptr);
    g_bytes_unref(png);
    if (!texture)
      return;
    gdk_clipboard_set_texture(gdk_display_get_clipboard(gdk_display_get_default()), texture);
    g_object_unref(texture);
    exportStatus("Image copied");
  }
  void save();
  void build();
  void show() {
    deferred = !capture->page->attached;
    if (deferred)
      return;
    visible = true;
    update();
    if (browserTesting())
      return;
    if (!window)
      build();
    update();
    gtk_window_present(GTK_WINDOW(window));
  }
  // The window is gone. The draft, its marks and its note remain.
  void closed() {
    noteText();
    if (text)
      g_signal_handlers_disconnect_by_data(gtk_text_view_get_buffer(GTK_TEXT_VIEW(text)), this);
    if (preview && GTK_IS_VIDEO(preview))
      if (auto *stream = gtk_video_get_media_stream(GTK_VIDEO(preview)))
        g_signal_handlers_disconnect_by_data(stream, this);
    window = canvas = status = text = share = prompt = unshare = discard = nullptr;
    undo = redo = hint = preview = nullptr;
    visible = deferred = false;
    drawing = false;
    g_clear_pointer(&image, cairo_surface_destroy);
  }
  void hide() {
    GtkWidget *open = window;
    if (open)
      g_signal_handlers_disconnect_by_data(open, this);
    closed();
    if (open)
      gtk_window_destroy(GTK_WINDOW(open));
  }
  bool testClick(const std::string &action) {
    if (!visible)
      return false;
    bool tap = action == "cover-tap", hold = action == "cover-drag";
    for (int i = 0; i < MarkCount; i++)
      if (!video && (action == markNames[i] || ((tap || hold) && i == MarkCover))) {
        tool = i;
        double from = tap ? 0.8 : i == MarkCover ? 0.61 : 0.1;
        double to = tap ? 0.8 : i == MarkCover ? 0.17 : 0.6;
        down(from * width, from * height);
        drag(to * width, to * height);
        if (!hold)
          up(to * width, to * height);
        return true;
      }
    if (action == "dismiss" || action == "close") {
      hide();
      return !visible;
    }
    if ((action == "undo" || action == "redo") && !video) {
      history(action == "redo");
      return true;
    }
    if (action == "undo-key" || action == "redo-key")
      return historyKey(GDK_KEY_z, GDK_CONTROL_MASK | (action == "redo-key" ? GDK_SHIFT_MASK : 0));
    if (action == "share") {
      if (!shared())
        note = "Gönder düğmesini kontrol et 🌙";
      shareNow();
      return true;
    }
    Capture *owner = capture;
    if (action == "pending" || action == "current")
      return shared() && pendingEdits() == (action == "pending");
    if (action == "discard") {
      if (pendingEdits())
        hide();
      else
        owner->perform("discard");
      return true;
    }
    if (action == "revoke" && shared()) {
      owner->perform("unshare");
      return true;
    }
    return false;
  }
};

// The picture keeps its shape inside the canvas.
void area(Review *r, int w, int h, double &x, double &y, double &scale) {
  scale = MIN((double)w / MAX(1, r->width), (double)h / MAX(1, r->height));
  x = (w - r->width * scale) / 2;
  y = (h - r->height * scale) / 2;
}
void canvasDraw(GtkDrawingArea *, cairo_t *cr, int w, int h, gpointer data) {
  Review *r = (Review *)data;
  cairo_set_source_rgb(cr, 0.16, 0.16, 0.17);
  cairo_paint(cr);
  double x, y, scale;
  area(r, w, h, x, y, scale);
  if (scale > 0) {
    cairo_translate(cr, x, y);
    cairo_scale(cr, scale, scale);
    r->paint(cr);
  }
}
bool canvasPoint(Review *r, double px, double py, double &ix, double &iy) {
  double x, y, scale;
  if (!r->canvas)
    return false;
  area(r, gtk_widget_get_width(r->canvas), gtk_widget_get_height(r->canvas), x, y, scale);
  if (scale <= 0) {
    r->interrupt();
    return false;
  }
  bool inside = px >= x && py >= y && px <= x + r->width * scale && py <= y + r->height * scale;
  ix = CLAMP(px - x, 0.0, r->width * scale) / scale;
  iy = CLAMP(py - y, 0.0, r->height * scale) / scale;
  return inside;
}
void dragBegin(GtkGestureDrag *, double x, double y, gpointer data) {
  Review *r = (Review *)data;
  double ix, iy;
  r->startX = x;
  r->startY = y;
  if (canvasPoint(r, x, y, ix, iy))
    r->down(ix, iy);
}
void dragUpdate(GtkGestureDrag *, double dx, double dy, gpointer data) {
  Review *r = (Review *)data;
  if (!r->drawing)
    return;
  double ix = 0, iy = 0;
  canvasPoint(r, r->startX + dx, r->startY + dy, ix, iy);
  r->drag(ix, iy);
}
void dragEnd(GtkGestureDrag *, double dx, double dy, gpointer data) {
  Review *r = (Review *)data;
  if (!r->drawing)
    return;
  double ix = 0, iy = 0;
  canvasPoint(r, r->startX + dx, r->startY + dy, ix, iy);
  r->up(ix, iy);
}
void toolChosen(GtkToggleButton *button, gpointer data) {
  if (gtk_toggle_button_get_active(button)) {
    Review *r = (Review *)data;
    r->tool = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(button), "moonship-tool"));
    r->redraw();
  }
}
// A button may end the review it belongs to. Leave its handler first.
void later(Review *r, std::function<void(Review *)> work) {
  std::shared_ptr<bool> alive = r->alive;
  soon([r, alive, work] {
    if (*alive)
      work(r);
  });
}
void clicked(GtkButton *button, gpointer data) {
  Review *r = (Review *)data;
  std::string action = (const char *)g_object_get_data(G_OBJECT(button), "moonship-action");
  later(r, [action](Review *r) {
    Capture *owner = r->capture;
    if (action == "undo" || action == "redo")
      r->history(action == "redo");
    else if (action == "share")
      r->shareNow();
    else if (action == "copy-image")
      r->copyImage();
    else if (action == "copy-request")
      r->copyRequest();
    else if (action == "save")
      r->save();
    else if (action == "discard" && r->pendingEdits())
      r->hide();
    else if (action == "discard")
      owner->perform("discard");
    else if (action == "revoke")
      owner->perform("unshare");
  });
}
gboolean reviewClosed(GtkWindow *, gpointer data) {
  ((Review *)data)->closed();
  return FALSE;
}
// Escape and Ctrl+W close the review. They never reach the Terminal.
gboolean reviewKey(GtkEventControllerKey *, guint keyval, guint, GdkModifierType state,
                   gpointer data) {
  Review *r = (Review *)data;
  unsigned held = state & (GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  if (r->historyKey(keyval, held))
    return TRUE;
  if ((!held && keyval == GDK_KEY_Escape) ||
      (held == GDK_CONTROL_MASK && gdk_keyval_to_lower(keyval) == 'w')) {
    if (r->window)
      gtk_window_close(GTK_WINDOW(r->window));
    return TRUE;
  }
  if (held == GDK_CONTROL_MASK && gdk_keyval_to_lower(keyval) == 's') {
    later(r, [](Review *r) { r->save(); });
    return TRUE;
  }
  return FALSE;
}
// GTK plays a clip only where a media backend is installed.
void posterInstead(Review *r) {
  if (!r->preview || !r->video || GTK_IS_PICTURE(r->preview))
    return;
  GtkWidget *box = gtk_widget_get_parent(r->preview);
  GtkWidget *picture = gtk_picture_new();
  g_mutex_lock(&r->video->lock);
  if (r->video->poster) {
    GdkTexture *texture = gdk_memory_texture_new(
        r->video->posterWidth, r->video->posterHeight, GDK_MEMORY_B8G8R8A8_PREMULTIPLIED,
        r->video->poster, (gsize)r->video->posterWidth * 4);
    gtk_picture_set_paintable(GTK_PICTURE(picture), GDK_PAINTABLE(texture));
    g_object_unref(texture);
  }
  g_mutex_unlock(&r->video->lock);
  gtk_widget_set_vexpand(picture, TRUE);
  gtk_box_insert_child_after(GTK_BOX(box), picture, r->preview);
  if (auto *stream = gtk_video_get_media_stream(GTK_VIDEO(r->preview)))
    g_signal_handlers_disconnect_by_data(stream, r);
  gtk_box_remove(GTK_BOX(box), r->preview);
  r->preview = picture;
  r->say("First frame shown. Save the clip to play it in a video player.");
}
void mediaFailed(GObject *stream, GParamSpec *, gpointer data) {
  Review *r = (Review *)data;
  if (gtk_media_stream_get_error(GTK_MEDIA_STREAM(stream)))
    later(r, [](Review *r) { posterInstead(r); });
}

void Review::save() {
  std::string bytes = attachment();
  if (bytes.empty() || !window)
    return;
  GtkFileDialog *dialog = gtk_file_dialog_new();
  gtk_file_dialog_set_initial_name(dialog, video ? "Moonship.mp4" : "Moonship.png");
  gtk_file_dialog_set_modal(dialog, TRUE);
  struct Saving {
    Review *review;
    std::shared_ptr<bool> alive;
    GBytes *bytes;
  };
  auto *saving = new Saving{this, alive, g_bytes_new(bytes.data(), bytes.size())};
  gtk_file_dialog_save(
      dialog, GTK_WINDOW(window), nullptr,
      [](GObject *source, GAsyncResult *result, gpointer data) {
        auto *saving = (Saving *)data;
        GFile *file = gtk_file_dialog_save_finish(GTK_FILE_DIALOG(source), result, nullptr);
        if (!file) {
          g_bytes_unref(saving->bytes);
          delete saving;
          return;
        }
        g_file_replace_contents_bytes_async(
            file, saving->bytes, nullptr, FALSE, G_FILE_CREATE_REPLACE_DESTINATION, nullptr,
            [](GObject *source, GAsyncResult *result, gpointer data) {
              auto *saving = (Saving *)data;
              GError *error = nullptr;
              bool ok = g_file_replace_contents_finish(G_FILE(source), result, nullptr, &error);
              if (*saving->alive) {
                if (ok)
                  saving->review->exportStatus("Capture saved");
                else
                  saving->review->say(error ? error->message : "Not saved");
              }
              g_clear_error(&error);
              g_bytes_unref(saving->bytes);
              delete saving;
            },
            saving);
        g_object_unref(file);
      },
      saving);
  g_object_unref(dialog);
}

void Review::build() {
  window = gtk_window_new();
  gtk_window_set_title(GTK_WINDOW(window), video ? "Review Recording" : "Mark Up Screenshot");
  gtk_window_set_transient_for(GTK_WINDOW(window), browserWindow());
  gtk_window_set_destroy_with_parent(GTK_WINDOW(window), TRUE);
  gtk_window_set_default_size(GTK_WINDOW(window), 820, 606);
  GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
  gtk_widget_set_size_request(box, 705, 402);
  for (auto side : {gtk_widget_set_margin_top, gtk_widget_set_margin_bottom,
                    gtk_widget_set_margin_start, gtk_widget_set_margin_end})
    side(box, 12);
  auto button = [this](const char *title, const char *action) {
    GtkWidget *b = gtk_button_new_with_label(title);
    g_object_set_data(G_OBJECT(b), "moonship-action", (gpointer)action);
    g_signal_connect(b, "clicked", G_CALLBACK(clicked), this);
    return b;
  };
  if (!video) {
    GtkWidget *bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    GtkWidget *choices = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
    gtk_widget_add_css_class(choices, "linked");
    GtkWidget *first = nullptr;
    for (int i = 0; i < MarkCount; i++) {
      GtkWidget *choice = gtk_toggle_button_new_with_label(markLabels[i]);
      gtk_widget_set_tooltip_text(choice, markHints[i]);
      if (first)
        gtk_toggle_button_set_group(GTK_TOGGLE_BUTTON(choice), GTK_TOGGLE_BUTTON(first));
      else
        first = choice;
      g_object_set_data(G_OBJECT(choice), "moonship-tool", GINT_TO_POINTER(i));
      gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(choice), i == tool);
      g_signal_connect(choice, "toggled", G_CALLBACK(toolChosen), this);
      gtk_box_append(GTK_BOX(choices), choice);
    }
    gtk_accessible_update_property(GTK_ACCESSIBLE(choices), GTK_ACCESSIBLE_PROPERTY_LABEL,
                                   "Drawing tool", -1);
    undo = button("Undo", "undo");
    redo = button("Redo", "redo");
    gtk_widget_set_tooltip_text(undo, "Undo mark (Ctrl+Z)");
    gtk_widget_set_tooltip_text(redo, "Redo mark (Ctrl+Shift+Z)");
    hint = gtk_label_new("");
    gtk_label_set_ellipsize(GTK_LABEL(hint), PANGO_ELLIPSIZE_END);
    redraw();
    gtk_widget_add_css_class(hint, "dim-label");
    gtk_widget_set_hexpand(hint, TRUE);
    gtk_label_set_xalign(GTK_LABEL(hint), 1);
    gtk_box_append(GTK_BOX(bar), choices);
    gtk_box_append(GTK_BOX(bar), undo);
    gtk_box_append(GTK_BOX(bar), redo);
    gtk_box_append(GTK_BOX(bar), hint);
    gtk_box_append(GTK_BOX(box), bar);
    canvas = gtk_drawing_area_new();
    gtk_widget_set_focusable(canvas, TRUE);
    gtk_widget_set_vexpand(canvas, TRUE);
    gtk_widget_set_hexpand(canvas, TRUE);
    gtk_widget_set_cursor_from_name(canvas, "crosshair");
    gtk_drawing_area_set_draw_func(GTK_DRAWING_AREA(canvas), canvasDraw, this, nullptr);
    gtk_accessible_update_property(
        GTK_ACCESSIBLE(canvas), GTK_ACCESSIBLE_PROPERTY_LABEL,
        "Annotation canvas. Drag to mark a region. Use Cover to hide pixels in the image.", -1);
    GtkGesture *drag = gtk_gesture_drag_new();
    g_signal_connect(drag, "drag-begin", G_CALLBACK(dragBegin), this);
    g_signal_connect(drag, "drag-update", G_CALLBACK(dragUpdate), this);
    g_signal_connect(drag, "cancel",
                     G_CALLBACK(+[](GtkGesture *, GdkEventSequence *, gpointer data) {
                       ((Review *)data)->interrupt();
                     }),
                     this);
    g_signal_connect(drag, "drag-end", G_CALLBACK(dragEnd), this);
    gtk_widget_add_controller(canvas, GTK_EVENT_CONTROLLER(drag));
    gtk_box_append(GTK_BOX(box), canvas);
  } else {
    preview = gtk_video_new_for_filename(video->file.c_str());
    gtk_widget_set_vexpand(preview, TRUE);
    gtk_box_append(GTK_BOX(box), preview);
    GtkMediaStream *stream = gtk_video_get_media_stream(GTK_VIDEO(preview));
    if (!stream || gtk_media_stream_get_error(stream))
      posterInstead(this);
    else
      g_signal_connect(stream, "notify::error", G_CALLBACK(mediaFailed), this);
  }
  status = gtk_label_new("");
  gtk_label_set_xalign(GTK_LABEL(status), 0);
  gtk_label_set_ellipsize(GTK_LABEL(status), PANGO_ELLIPSIZE_END);
  gtk_box_append(GTK_BOX(box), status);
  GtkWidget *scroll = gtk_scrolled_window_new();
  gtk_scrolled_window_set_min_content_height(GTK_SCROLLED_WINDOW(scroll), 52);
  gtk_scrolled_window_set_has_frame(GTK_SCROLLED_WINDOW(scroll), TRUE);
  text = gtk_text_view_new();
  gtk_text_view_set_wrap_mode(GTK_TEXT_VIEW(text), GTK_WRAP_WORD_CHAR);
  gtk_text_view_set_left_margin(GTK_TEXT_VIEW(text), 6);
  gtk_text_view_set_right_margin(GTK_TEXT_VIEW(text), 6);
  gtk_text_view_set_top_margin(GTK_TEXT_VIEW(text), 5);
  gtk_text_view_set_bottom_margin(GTK_TEXT_VIEW(text), 5);
  GtkTextBuffer *buffer = gtk_text_view_get_buffer(GTK_TEXT_VIEW(text));
  gtk_text_buffer_set_text(buffer, note.c_str(), -1);
  gtk_text_buffer_set_enable_undo(buffer, TRUE);
  g_signal_connect(buffer, "changed",
                   G_CALLBACK(+[](GtkTextBuffer *, gpointer data) { ((Review *)data)->update(); }),
                   this);
  gtk_accessible_update_property(GTK_ACCESSIBLE(text), GTK_ACCESSIBLE_PROPERTY_LABEL,
                                 "Note for the agent", -1);
  gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(scroll), text);
  gtk_box_append(GTK_BOX(box), scroll);
  GtkWidget *row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
  discard = button("Discard", "discard");
  GtkWidget *saveButton = button("Save…", "save");
  gtk_box_append(GTK_BOX(row), discard);
  gtk_box_append(GTK_BOX(row), saveButton);
  if (!video)
    gtk_box_append(GTK_BOX(row), button("Copy Image", "copy-image"));
  GtkWidget *gap = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
  gtk_widget_set_hexpand(gap, TRUE);
  gtk_box_append(GTK_BOX(row), gap);
  unshare = button("Revoke", "revoke");
  gtk_widget_set_tooltip_text(
      unshare, "Stop agents from retrieving this share. Files already saved are unchanged.");
  prompt = button("Copy Request", "copy-request");
  gtk_widget_set_tooltip_text(prompt,
                              "Copy a request for the agent. Nothing is sent to the Terminal.");
  share = button("Share with Agents", "share");
  gtk_widget_add_css_class(share, "suggested-action");
  gtk_box_append(GTK_BOX(row), unshare);
  gtk_box_append(GTK_BOX(row), prompt);
  gtk_box_append(GTK_BOX(row), share);
  gtk_box_append(GTK_BOX(box), row);
  gtk_window_set_child(GTK_WINDOW(window), box);
  GtkEventController *keys = gtk_event_controller_key_new();
  gtk_event_controller_set_propagation_phase(keys, GTK_PHASE_CAPTURE);
  g_signal_connect(keys, "key-pressed", G_CALLBACK(reviewKey), this);
  gtk_widget_add_controller(window, keys);
  g_signal_connect(window, "close-request", G_CALLBACK(reviewClosed), this);
}

void tick(std::weak_ptr<Page> weak, unsigned long generation) {
  Capture *c = captureOf(weak, generation);
  if (!c || !c->recording)
    return;
  long seconds = (long)(monotonic() - c->start);
  if (seconds != c->seconds) {
    c->seconds = seconds;
    refreshTabs(c->page->anchor);
  }
  if (seconds >= 60) {
    c->stop();
    return;
  }
  after(250, [weak, generation] { tick(weak, generation); });
}
Capture *forPage(const P &page) {
  if (!page->capture) {
    page->capture.reset(new Capture);
    page->capture->page = page.get();
  }
  return page->capture.get();
}
} // namespace

Capture::Capture() {}
Capture::~Capture() { g_clear_handle_id(&frameTimeout, g_source_remove); }

void Capture::reset(const std::string &error) {
  generation++;
  bool reported = recorder != 0;
  recorder = 0;
  busy = recording = stopping = byAgent = false;
  waitingForFrame = false;
  g_clear_handle_id(&frameTimeout, g_source_remove);
  encoder = nullptr;
  failure = error;
  Response reply = std::move(waiting);
  waiting = nullptr;
  if (reply)
    reply("", error.empty() ? "Recording canceled" : error);
  if (reported)
    updateBrowserActivity(page->anchor);
  else
    refreshTabs(page->anchor);
}
void Capture::revoke() {
  feedback = Json();
  attachment.clear();
  agentClip.clear();
  review.reset();
  reset("");
}
void Capture::hide() {
  // A covered pane sleeps and no longer receives paint callbacks. Only
  // count time spent waiting while the page can actually produce a frame.
  g_clear_handle_id(&frameTimeout, g_source_remove);
  // Keep a covered review on its page. A user-dismissed draft stays hidden.
  if (review && review->visible) {
    review->hide();
    review->deferred = true;
  }
  if (recording)
    stop();
}
void Capture::fail(const std::string &reason) {
  bool alert = !byAgent && !browserTesting() && page->attached;
  reset(reason);
  if (alert)
    noticeSheet(reason, "");
}
void Capture::present(const std::string &data, int width, int height) {
  feedback = Json();
  attachment.clear();
  review.reset(new Review(this, data, encoder, width, height));
  reset("");
  review->show();
}
void Capture::finish() {
  if (stopping)
    return;
  stopping = true;
  std::shared_ptr<Movie> video = encoder;
  if (!video) {
    fail("Could not finish the recording. Try a shorter clip.");
    return;
  }
  std::weak_ptr<Page> weak = owner();
  unsigned long mine = generation;
  video->finish(MIN(60.0, end - start), [weak, mine](const std::string &movie) {
    Capture *c = captureOf(weak, mine);
    if (!c)
      return;
    if (movie.empty()) {
      c->fail("Could not finish the recording. Try a shorter clip.");
    } else if (!c->byAgent) {
      c->present(movie, 0, 0);
    } else {
      Response reply = std::move(c->waiting);
      c->waiting = nullptr;
      c->clipOwner = c->recorder;
      c->agentClip = movie; // A failed exclusive file create can be retried.
      c->reset("");
      if (reply)
        reply(movie, "");
    }
  });
}
void Capture::stop() {
  if (!recording)
    return;
  recording = false;
  end = monotonic();
  refreshTabs(page->anchor);
  finish();
}
// The frame on screen is the screenshot. Nothing is rendered again.
void Capture::takeStill() {
  waitingForFrame = false;
  g_clear_handle_id(&frameTimeout, g_source_remove);
  GBytes *pixels = g_bytes_ref(page->pixels);
  int width = page->pixelWidth, height = page->pixelHeight;
  std::weak_ptr<Page> weak = owner();
  unsigned long mine = generation;
  offMain([pixels, width, height, weak, mine]() -> std::function<void()> {
    auto png = std::make_shared<std::string>(framePNG(pixels, width, height));
    g_bytes_unref(pixels);
    return [png, width, height, weak, mine] {
      Capture *c = captureOf(weak, mine);
      if (!c)
        return;
      if (png->empty() || png->size() > kLimit)
        c->fail("Could not capture the page. Try a smaller viewport.");
      else
        c->present(*png, width, height);
    };
  });
}
void Capture::requestStill() {
  if (!page->host || page->forgotten || !page->attached) {
    fail("Show this tab before capturing it");
    return;
  }
  if (page->pixels) {
    takeStill();
    return;
  }
  waitingForFrame = true;
  std::weak_ptr<Page> weak = owner();
  unsigned long current = generation;
  frameTimeout = after(5000, [weak, current] {
    if (Capture *c = captureOf(weak, current)) {
      c->frameTimeout = 0;
      c->fail("Chromium did not return a frame");
    }
  });
  page->host->invalidate(page->host, PET_VIEW);
}
std::string Capture::begin(bool video, bool agent) {
  if (busy)
    return "A capture is already in progress";
  if (!page->attached || !page->host || (!browserTesting() && !windowShown()))
    return "Show this tab before recording";
  if (review && !agent) {
    review->show();
    return "";
  }
  page->ensureObserver();
  if (video) {
    encoder = newMovie();
    if (!encoder)
      return "Moonship could not load the video encoder";
  }
  // A new draft and the earlier share are distinct revisions. Keep the old
  // share until its replacement has actually been captured.
  if (!agent)
    address = page->address;
  failure.clear();
  byAgent = agent;
  if (agent)
    agentClip.clear();
  busy = true;
  recording = video;
  seconds = 0;
  start = monotonic();
  page->stopPicking();
  refreshTabs(page->anchor);
  if (video) {
    encoder->frame(page->pixels, page->pixelWidth, page->pixelHeight);
    page->host->invalidate(page->host, PET_VIEW);
    std::weak_ptr<Page> weak = owner();
    unsigned long mine = generation;
    after(250, [weak, mine] { tick(weak, mine); });
  } else {
    requestStill();
  }
  return failure;
}
void Capture::perform(const std::string &op) {
  if (op == "discard") {
    review.reset();
  } else if (op == "unshare") {
    attachment.clear();
    feedback = Json();
    if (review)
      review->update();
  } else if (op == "review") {
    if (review)
      review->show();
  } else if (op == "record" && recording) {
    // Stopping an agent recording from the strip cancels its export.
    if (byAgent)
      reset("Recording stopped by the user");
    else
      stop();
  } else if (!busy) {
    std::string error = begin(op == "record", false);
    if (!error.empty() && failure.empty())
      fail(error);
  }
  refreshTabs(page->anchor);
}
void Capture::publish(const std::string &data, Json details) {
  if (page->forgotten || !review || data.empty())
    return;
  std::string id = uuid();
  for (auto &c : id)
    c = g_ascii_toupper(c);
  details.set("id", id);
  // The live tab remains available. Keep its address out of covered revisions.
  details.set("url", review->hasCover() ? "" : address);
  details.set("page", page->number);
  details.set("bytes", (unsigned long)data.size());
  attachment = data;
  feedback = details;
  refreshTabs(page->anchor);
  review->update();
}
void Capture::agent(const std::vector<std::string> &args, unsigned caller, Response reply) {
  const std::string &op = args[0];
  if (args.size() == 2 && op == "feedback") {
    reply(feedback.isNull() ? "null" : feedback.dump(), "");
    return;
  }
  if (args.size() == 3 && op == "attachment") {
    if (!feedback.isNull() && args[2] == feedback["id"].str())
      reply(attachment, "");
    else
      reply("", "No shared attachment with this id on this page");
    return;
  }
  if (args.size() == 3 && op == "record") {
    if (args[2] == "start") {
      std::string error = begin(true, true);
      if (error.empty()) {
        recorder = caller;
        refreshTabs(page->anchor);
        reply("", "");
      } else
        reply("", error);
      return;
    }
    if (args[2] == "stop") {
      unsigned holder = !agentClip.empty() ? clipOwner : recorder;
      if (holder && holder != caller) {
        reply("", "Only the recording terminal can export this clip");
      } else if (!agentClip.empty()) {
        reply(agentClip, "");
      } else if (!byAgent || waiting) {
        reply("", failure.empty() ? "No agent recording on this page" : failure);
      } else {
        waiting = reply;
        stop();
      }
      return;
    }
  }
  reply("", "See moonship browser help");
}

Page::Page() {}
Page::~Page() {
  capture.reset();
  g_clear_object(&texture);
  g_clear_object(&popup);
  g_clear_pointer(&pixels, g_bytes_unref);
}

bool captureBusy(const P &page) { return page->capture && page->capture->busy; }
bool captureRecording(const P &page) { return page->capture && page->capture->recording; }
bool captureDraft(const P &page) { return page->capture && page->capture->review; }
bool captureReviewing(const P &page) { return captureDraft(page) && page->capture->review->visible; }
bool captureShared(const P &page) { return page->capture && !page->capture->feedback.isNull(); }
long captureSeconds(const P &page) { return page->capture ? page->capture->seconds : 0; }
unsigned captureRecorder(const P &page) { return page->capture ? page->capture->recorder : 0; }
std::string captureFailure(const P &page) { return page->capture ? page->capture->failure : ""; }
void capturePerform(const P &page, const std::string &op) { forPage(page)->perform(op); }
void captureAgent(const P &page, const std::vector<std::string> &args, unsigned caller,
                  Response reply) {
  forPage(page)->agent(args, caller, reply);
}
void captureHide(const P &page) {
  if (page->capture)
    page->capture->hide();
}
// An explicit dismissal, navigation or tab change supersedes the request.
// Preserve existing drafts and recordings, but never photograph a new page.
void captureDismiss(const P &page) {
  page->markWhenShown = false;
  if (Capture *c = page->capture.get()) {
    if (c->busy && !c->encoder)
      c->reset("");
    if (c->review)
      c->review->deferred = false;
  }
}
void captureReattach(const P &page) {
  Capture *c = page->capture.get();
  if (!c || !page->attached || !page->awake)
    return;
  if (c->waitingForFrame && !c->frameTimeout)
    c->requestStill();
  if (c->review && c->review->deferred)
    c->review->show();
}
void captureRevoke(const P &page) {
  if (page->capture)
    page->capture->revoke();
}
// Chromium painted the page. A waiting screenshot or a recording takes it.
void capturePainted(const P &page) {
  Capture *c = page->capture.get();
  if (!c || !c->busy)
    return;
  if (c->frameTimeout)
    c->takeStill();
  if (c->recording && c->encoder)
    c->encoder->frame(page->pixels, page->pixelWidth, page->pixelHeight);
}
bool captureTest(const P &page, const std::string &action) {
  return browserTesting() && page->capture && page->capture->review &&
         page->capture->review->testClick(action);
}

// ---- Tabs ---------------------------------------------------------------

// Only explicit snapshots of web tabs go to disk. Recently closed URLs
// live in this App alone and expire with the Terminal.
static std::map<unsigned, std::vector<std::string>> closedTabs;

bool hasClosedTab(unsigned anchor) {
  auto found = closedTabs.find(anchor);
  return found != closedTabs.end() && !found->second.empty();
}
void forgetTabs(unsigned anchor) { closedTabs.erase(anchor); }
static bool eligible(const std::string &address) {
  return address.size() <= 8192 && webURL(address);
}
void rememberTab(const P &page) {
  if (page->forgotten || !eligible(page->address))
    return;
  auto &stack = closedTabs[page->anchor];
  if (stack.size() >= 10)
    stack.erase(stack.begin());
  stack.push_back(page->address);
}
static std::string tabsFile() {
  std::string folder = dataFolder();
  return folder.empty() ? "" : folder + "/PersonalTabs.json";
}
static void saveTabs(const P &page, const Json &snapshot) {
  std::string folder = dataFolder(), body = snapshot.dump();
  std::string temporary = folder + "/" + uuid();
  bool ok = !folder.empty() && !g_mkdir_with_parents(folder.c_str(), 0700);
  int fd = ok ? open(temporary.c_str(), O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, 0600)
              : -1;
  ok = fd >= 0;
  for (size_t at = 0; ok && at < body.size();) {
    ssize_t wrote = write(fd, body.data() + at, body.size() - at);
    if (wrote < 0 && errno == EINTR)
      continue;
    ok = wrote > 0;
    at += ok ? wrote : 0;
  }
  if (fd >= 0)
    ok = !close(fd) && ok;
  ok = ok && !rename(temporary.c_str(), tabsFile().c_str());
  if (!ok) {
    if (fd >= 0)
      unlink(temporary.c_str());
    browserNotice(page, "Could not save tabs");
  }
}
void manageTabs(unsigned anchor, const P &page, const std::string &op,
                const std::vector<P> &tabs) {
  if (op == "reopen") {
    auto &stack = closedTabs[anchor];
    P restored = stack.empty() ? nullptr : openTab(anchor, stack.back());
    if (restored) {
      stack.pop_back();
      restored->activate(true);
    } else
      browserNotice(page, "No recently closed tabs in this Terminal");
    return;
  }
  if (op == "forget-tabs") {
    if (tabsFile().empty() || unlink(tabsFile().c_str()))
      browserNotice(page, "No saved tabs to remove");
    return;
  }
  if (op == "save-tabs") {
    Json addresses = Json::array();
    unsigned long selected = 0;
    for (auto &tab : tabs)
      if (eligible(tab->address)) {
        if (tab == page)
          selected = addresses.a.size();
        addresses.push(tab->address);
      }
    size_t count = addresses.a.size();
    if (!count || count > 24) {
      browserNotice(page, "Open between 1 and 24 web tabs to save a group");
      return;
    }
    Json snapshot = Json::object();
    snapshot.set("tabs", addresses);
    snapshot.set("active", selected);
    if (browserTesting()) {
      saveTabs(page, snapshot);
      return;
    }
    std::weak_ptr<Page> weak = page;
    confirmSheet("Save tabs on this computer (" + std::to_string(count) + ")?",
                 "This replaces the saved group. Full URLs may include private links and tokens. "
                 "Addresses with embedded passwords are skipped. Restore from Browser Actions "
                 "after reopening Moonship.",
                 "Save Tabs", [weak, snapshot](bool yes) {
                   if (yes)
                     saveTabs(weak.lock(), snapshot);
                 });
    return;
  }
  if (op == "restore-tabs") {
    std::string body;
    int fd = tabsFile().empty() ? -1 : open(tabsFile().c_str(), O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    struct stat info;
    if (fd >= 0 && !fstat(fd, &info) && S_ISREG(info.st_mode) && info.st_size <= 2 * 1024 * 1024) {
      body.resize((size_t)info.st_size);
      size_t at = 0;
      while (at < body.size()) {
        ssize_t got = read(fd, &body[at], body.size() - at);
        if (got < 0 && errno == EINTR)
          continue;
        if (got <= 0)
          break;
        at += got;
      }
      body.resize(at);
    }
    if (fd >= 0)
      close(fd);
    Json snapshot;
    bool parsed = !body.empty() && Json::parse(body.data(), body.size(), snapshot) &&
                  snapshot.isObject();
    const Json &entries = parsed ? snapshot["tabs"] : Json::null;
    if (!entries.isArray() || entries.a.empty() || entries.a.size() > 24) {
      browserNotice(page, "No saved tabs to restore");
      return;
    }
    size_t selected = snapshot["active"].isNumber() && snapshot["active"].num() >= 0
                          ? (size_t)snapshot["active"].num()
                          : 0;
    P active;
    std::vector<P> available = tabs;
    for (size_t i = 0; i < entries.a.size(); i++) {
      const Json &address = entries.a[i];
      if (!address.isString() || !eligible(address.str()))
        continue;
      P existing;
      for (auto &tab : available)
        if (tab->address == address.str()) {
          existing = tab;
          break;
        }
      P opened = existing ? existing : openTab(anchor, address.str());
      if (!opened) {
        browserNotice(page, "Could not restore all tabs");
        break;
      }
      if (existing)
        available.erase(std::remove(available.begin(), available.end(), existing),
                        available.end());
      if (!active || i == selected)
        active = opened;
    }
    if (active)
      active->activate(true);
  }
}
