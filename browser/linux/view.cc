// One pane per Terminal sits in the App's GtkOverlay, above the OpenGL
// area. Its tab strip and address row are drawn here. The page below them
// is the texture Chromium painted. Every event comes from GTK, so the pane
// works the same on Wayland and X11.
#include "page.h"

#include <algorithm>
#include <cmath>
#include <cstring>

#include "include/capi/cef_context_menu_handler_capi.h"
#include "include/capi/cef_dialog_handler_capi.h"
#include "include/capi/cef_jsdialog_handler_capi.h"

// ---- A widget with no layout or drawing of its own ----------------------

namespace {
struct Hooks {
  std::function<void(int, int)> allocate;
  std::function<void(GtkSnapshot *, int, int)> draw;
  std::function<bool(double, double)> contains;
};
struct Area {
  GtkWidget parent;
  Hooks *hooks;
};
struct AreaClass {
  GtkWidgetClass parent;
};
gpointer areaParent;

void areaMeasure(GtkWidget *, GtkOrientation, int, int *minimum, int *natural, int *minBase,
                 int *naturalBase) {
  *minimum = *natural = 0;
  *minBase = *naturalBase = -1;
}
void areaAllocate(GtkWidget *widget, int width, int height, int) {
  Hooks *hooks = ((Area *)widget)->hooks;
  if (hooks && hooks->allocate)
    hooks->allocate(width, height);
  for (GtkWidget *child = gtk_widget_get_first_child(widget); child;
       child = gtk_widget_get_next_sibling(child))
    if (GTK_IS_POPOVER(child))
      gtk_popover_present(GTK_POPOVER(child));
}
void areaSnapshot(GtkWidget *widget, GtkSnapshot *snapshot) {
  Hooks *hooks = ((Area *)widget)->hooks;
  if (hooks && hooks->draw)
    hooks->draw(snapshot, gtk_widget_get_width(widget), gtk_widget_get_height(widget));
  for (GtkWidget *child = gtk_widget_get_first_child(widget); child;
       child = gtk_widget_get_next_sibling(child))
    if (!GTK_IS_NATIVE(child))
      gtk_widget_snapshot_child(widget, child, snapshot);
}
gboolean areaContains(GtkWidget *widget, double x, double y) {
  Hooks *hooks = ((Area *)widget)->hooks;
  if (hooks && hooks->contains)
    return hooks->contains(x, y);
  return x >= 0 && y >= 0 && x < gtk_widget_get_width(widget) &&
         y < gtk_widget_get_height(widget);
}
void areaDispose(GObject *object) {
  GtkWidget *widget = GTK_WIDGET(object);
  for (GtkWidget *child; (child = gtk_widget_get_first_child(widget));)
    gtk_widget_unparent(child);
  Area *area = (Area *)object;
  delete area->hooks;
  area->hooks = nullptr;
  G_OBJECT_CLASS(areaParent)->dispose(object);
}
void areaClassInit(gpointer klass, gpointer) {
  areaParent = g_type_class_peek_parent(klass);
  G_OBJECT_CLASS(klass)->dispose = areaDispose;
  GtkWidgetClass *widget = GTK_WIDGET_CLASS(klass);
  widget->measure = areaMeasure;
  widget->size_allocate = areaAllocate;
  widget->snapshot = areaSnapshot;
  widget->contains = areaContains;
  gtk_widget_class_set_css_name(widget, "moonship-browser");
}
GtkWidget *areaNew(Hooks *hooks) {
  static GType type;
  if (!type)
    type = g_type_register_static_simple(GTK_TYPE_WIDGET, "MoonshipBrowserArea", sizeof(AreaClass),
                                         (GClassInitFunc)areaClassInit, sizeof(Area), nullptr,
                                         (GTypeFlags)0);
  GtkWidget *widget = GTK_WIDGET(g_object_new(type, nullptr));
  ((Area *)widget)->hooks = hooks;
  return widget;
}

struct Button {
  std::string id, label, icon, title;
  double x = 0, y = 0, w = 0, h = 28;
  bool enabled = true, chosen = false;
  int tint = 0; // 1 accent, 2 red, 3 green
  P tab;
  std::vector<BrowserActivity> rows;
};

struct Pane {
  unsigned anchor = 0;
  GtkWidget *root = nullptr, *chrome = nullptr, *entry = nullptr, *web = nullptr;
  GtkIMContext *im = nullptr;
  P page;
  GdkRectangle frame = {0, 0, 0, 0};
  std::vector<Button> buttons;
  std::string hot, pressed;
  // Input
  bool filtering = false, composing = false, edited = false, finding = false, syncing = false;
  std::string committed;
  unsigned held = 0;
  int clicks = 0;
  double pointerX = 0, pointerY = 0, restX = 0, restY = 0, speedX = 0, speedY = 0;
  guint fling = 0;
  gint64 flingTime = 0;
};
std::map<unsigned, Pane *> panes;
double stripColor[3] = {0.11, 0.11, 0.12};
bool dragging;
GtkCssProvider *style;

Pane *paneFor(unsigned anchor) {
  auto found = panes.find(anchor);
  return found == panes.end() ? nullptr : found->second;
}
Pane *paneOf(const P &page) {
  Pane *pane = page ? paneFor(page->anchor) : nullptr;
  return pane && pane->page == page ? pane : nullptr;
}
bool dark() { return 0.2126 * stripColor[0] + 0.7152 * stripColor[1] + 0.0722 * stripColor[2] < 0.5; }
void ink(cairo_t *cr, double alpha) {
  double v = dark() ? 1 : 0;
  cairo_set_source_rgba(cr, v, v, v, alpha);
}
void tinted(cairo_t *cr, int tint, double alpha) {
  if (tint == 1)
    cairo_set_source_rgba(cr, 0.31, 0.49, 1.0, alpha);
  else if (tint == 2)
    cairo_set_source_rgba(cr, 1.0, 0.27, 0.23, alpha);
  else if (tint == 3)
    cairo_set_source_rgba(cr, 0.2, 0.78, 0.35, alpha);
  else
    ink(cr, alpha);
}
void rounded(cairo_t *cr, double x, double y, double w, double h, double r) {
  r = MIN(r, MIN(w, h) / 2);
  cairo_new_sub_path(cr);
  cairo_arc(cr, x + w - r, y + r, r, -G_PI / 2, 0);
  cairo_arc(cr, x + w - r, y + h - r, r, 0, G_PI / 2);
  cairo_arc(cr, x + r, y + h - r, r, G_PI / 2, G_PI);
  cairo_arc(cr, x + r, y + r, r, G_PI, 3 * G_PI / 2);
  cairo_close_path(cr);
}
} // namespace

// The symbols are drawn, not looked up. An icon theme may be missing.
void drawIcon(cairo_t *cr, const std::string &name, double x, double y, double size) {
  cairo_save(cr);
  cairo_translate(cr, x, y);
  cairo_scale(cr, size / 16, size / 16);
  cairo_set_line_width(cr, 1.5);
  cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
  cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
  auto line = [cr](double a, double b, double c, double d) {
    cairo_move_to(cr, a, b);
    cairo_line_to(cr, c, d);
  };
  auto path = [cr](std::initializer_list<double> points) {
    bool start = true;
    for (auto p = points.begin(); p + 1 < points.end() + 1 && p != points.end(); p += 2) {
      if (start)
        cairo_move_to(cr, p[0], p[1]);
      else
        cairo_line_to(cr, p[0], p[1]);
      start = false;
    }
  };
  auto circle = [cr](double cx, double cy, double r) {
    cairo_new_sub_path(cr);
    cairo_arc(cr, cx, cy, r, 0, 2 * G_PI);
  };
  if (name == "close") {
    line(4.5, 4.5, 11.5, 11.5);
    line(11.5, 4.5, 4.5, 11.5);
  } else if (name == "minus") {
    line(3.5, 8, 12.5, 8);
  } else if (name == "plus") {
    line(8, 3.5, 8, 12.5);
    line(3.5, 8, 12.5, 8);
  } else if (name == "expand") {
    path({3, 7, 3, 3, 7, 3});
    path({13, 9, 13, 13, 9, 13});
    line(3, 3, 6.5, 6.5);
    line(13, 13, 9.5, 9.5);
  } else if (name == "shrink") {
    path({7, 3, 7, 7, 3, 7});
    path({9, 13, 9, 9, 13, 9});
    line(7, 7, 3.5, 3.5);
    line(9, 9, 12.5, 12.5);
  } else if (name == "more") {
    for (double cx : {3.5, 8.0, 12.5})
      circle(cx, 8, 1.25);
    cairo_fill(cr);
  } else if (name == "rows" || name == "columns") {
    rounded(cr, 2.5, 2.5, 11, 11, 2.5);
    if (name == "rows")
      line(2.5, 8, 13.5, 8);
    else
      line(8, 2.5, 8, 13.5);
  } else if (name == "record") {
    circle(8, 8, 5.75);
    cairo_stroke(cr);
    circle(8, 8, 2.6);
    cairo_fill(cr);
  } else if (name == "stop") {
    circle(8, 8, 5.75);
    cairo_stroke(cr);
    cairo_rectangle(cr, 5.6, 5.6, 4.8, 4.8);
    cairo_fill(cr);
  } else if (name == "hourglass") {
    line(4, 2.5, 12, 2.5);
    line(4, 13.5, 12, 13.5);
    cairo_move_to(cr, 4.75, 2.5);
    cairo_curve_to(cr, 4.75, 7, 11.25, 9, 11.25, 13.5);
    cairo_move_to(cr, 11.25, 2.5);
    cairo_curve_to(cr, 11.25, 7, 4.75, 9, 4.75, 13.5);
  } else if (name == "pencil") {
    path({3, 13, 3.6, 10.4, 10.8, 3.2, 12.8, 5.2, 5.6, 12.4, 3, 13});
    line(9.4, 4.6, 11.4, 6.6);
  } else if (name == "picture") {
    rounded(cr, 2, 3, 12, 10, 2);
    path({3.5, 11, 6.5, 7.5, 9, 10, 10.5, 8.5, 12.5, 10.8});
    cairo_stroke(cr);
    circle(10.4, 6, 1);
    cairo_fill(cr);
  } else if (name == "shared") {
    circle(6.5, 5.5, 2.3);
    cairo_move_to(cr, 2.5, 13);
    cairo_curve_to(cr, 2.5, 9.6, 10.5, 9.6, 10.5, 13);
    path({10.8, 6.6, 12.2, 8, 14.5, 5});
  } else if (name == "scope") {
    circle(8, 8, 4.5);
    line(8, 1.5, 8, 4);
    line(8, 12, 8, 14.5);
    line(1.5, 8, 4, 8);
    line(12, 8, 14.5, 8);
    cairo_stroke(cr);
    circle(8, 8, 1);
    cairo_fill(cr);
  } else if (name == "cancel") {
    circle(8, 8, 6);
    line(5.8, 5.8, 10.2, 10.2);
    line(10.2, 5.8, 5.8, 10.2);
  } else if (name == "check") {
    circle(8, 8, 6);
    path({5.2, 8.2, 7.2, 10.2, 10.8, 6});
  } else if (name == "code") {
    path({5.5, 4.5, 2, 8, 5.5, 11.5});
    path({10.5, 4.5, 14, 8, 10.5, 11.5});
    line(9, 3.5, 7, 12.5);
  } else if (name == "terminal") {
    rounded(cr, 1.5, 2.5, 13, 11, 2.5);
    path({4.5, 6, 6.8, 8, 4.5, 10});
    line(8.5, 10.5, 11.5, 10.5);
  } else if (name == "sparkles") {
    path({8, 2, 9.3, 6.7, 14, 8, 9.3, 9.3, 8, 14, 6.7, 9.3, 2, 8, 6.7, 6.7, 8, 2});
    cairo_fill(cr);
  } else if (name == "chevron-down") {
    path({4, 6, 8, 10, 12, 6});
  } else if (name == "globe") {
    circle(8, 8, 6);
    cairo_stroke(cr);
    cairo_save(cr);
    cairo_translate(cr, 8, 8);
    cairo_scale(cr, 2.6 / 6, 1);
    circle(0, 0, 6);
    cairo_restore(cr);
    line(2, 8, 14, 8);
  } else if (name == "back") {
    path({10, 3.5, 5.5, 8, 10, 12.5});
  } else if (name == "forward") {
    path({6, 3.5, 10.5, 8, 6, 12.5});
  } else if (name == "reload") {
    cairo_new_sub_path(cr);
    cairo_arc(cr, 8, 8, 5, -G_PI / 3, G_PI * 1.45);
    cairo_stroke(cr);
    path({10.2, 1.6, 10.6, 4.4, 13.4, 4});
  }
  cairo_stroke(cr);
  cairo_restore(cr);
}

static PangoLayout *label(GtkWidget *widget, const std::string &words, double size, bool medium) {
  PangoLayout *layout = gtk_widget_create_pango_layout(widget, words.c_str());
  PangoFontDescription *font =
      pango_font_description_copy(pango_context_get_font_description(
          gtk_widget_get_pango_context(widget)));
  pango_font_description_set_absolute_size(font, size * PANGO_SCALE);
  pango_font_description_set_weight(font, medium ? PANGO_WEIGHT_MEDIUM : PANGO_WEIGHT_NORMAL);
  pango_layout_set_font_description(layout, font);
  pango_font_description_free(font);
  pango_layout_set_single_paragraph_mode(layout, TRUE);
  return layout;
}
static double textWidth(GtkWidget *widget, const std::string &words) {
  PangoLayout *layout = label(widget, words, 12, true);
  int w = 0;
  pango_layout_get_pixel_size(layout, &w, nullptr);
  g_object_unref(layout);
  return w;
}

// ---- The strip ----------------------------------------------------------

// Same geometry as the AppKit strip. Its origin is the bottom left there
// and the top left here.
static void layoutStrip(Pane *pane) {
  P self = pane->page;
  if (!self)
    return;
  auto tabs = group(pane->anchor);
  double width = pane->frame.width;
  int tall = self->stripHeight;
  bool stacked = tall > 40;
  double y = stacked ? 35 : 4;
  std::vector<Button> out;
  out.reserve(32);
  auto button = [&](const std::string &key, const std::string &tip, const char *icon,
                    const std::string &title, double x, double w) -> Button & {
    Button b;
    b.id = key;
    b.label = tip;
    b.icon = icon ? icon : "";
    b.title = title;
    b.x = x;
    b.y = tall - y - 28;
    b.w = MAX(1.0, w);
    out.push_back(b);
    return out.back();
  };
  double end = width - 4;
  auto right = [&](const char *key, const std::string &tip, const char *icon) -> Button & {
    end -= 28;
    return button(key, tip, icon, "", end, 28);
  };
  if (width >= 180)
    right("close", "Close Tab (Ctrl+W)", "close");
  if (width >= 240)
    right("hide", "Hide Browser Pane (Ctrl+Shift+B)", "minus");
  if (width >= 314)
    right("zoom",
          self->standalone ? "Return to Terminal Split"
          : self->zoomed   ? "Restore Split"
                           : "Zoom Browser Pane (Ctrl+Shift+Enter)",
          self->zoomed ? "shrink" : "expand");
  right("more", "Browser Actions", "more");
  if (width >= 350 && !self->standalone)
    right("axis", self->side < 2 ? "Move Below" : "Move Right",
          self->side < 2 ? "rows" : "columns");
  double tabsEnd = end;
  if (stacked) {
    y = 3;
    end = width - 4;
  }
  // Keep the controls stationary during agent activity, even on fast polls.
  double floorX = stacked ? MIN(175.0, MAX(96.0, width - 116)) : (width >= 620 ? 279 : 94);
  double badge = !stacked && end >= 176 ? MIN(width >= 800 ? 148.0 : 112.0, end - 94) : 0;
  double statusX = end - badge;
  if (badge)
    end = statusX - 4;
  if (captureRecording(self)) {
    double w = end >= floorX + 80 ? 80 : 28;
    long seconds = captureSeconds(self);
    char time[16];
    g_snprintf(time, sizeof(time), seconds >= 60 ? "1:00" : "0:%02ld", seconds);
    end -= w;
    button("record", "Stop Recording", "stop", w > 28 ? time : "", end, w).tint = 2;
  } else if (captureBusy(self)) {
    if (end >= floorX + 28)
      right("processing", "Preparing Capture…", "hourglass").enabled = false;
  } else if (!captureDraft(self) && end >= floorX + 56) {
    right("record", "Record Page (silent, up to 60 seconds)", "record");
    right("annotate", "Mark Up Screenshot (Ctrl+Shift+M)", "pencil");
  }
  if (captureDraft(self) && end >= floorX + 28) {
    double w = stacked && end >= floorX + 87 ? 87 : 28;
    end -= w;
    button("review", "Review Capture…", "picture", w > 28 ? "Review" : "", end, w).tint = 1;
  }
  if (captureShared(self) && end >= floorX + 28)
    right("unshare", "Capture shared. Click to revoke access.", "shared").tint = 3;
  if (end >= floorX + 28) {
    Button &pick = right("pick",
                         self->picking  ? "Select an element or click to cancel"
                         : self->picked ? "Element selected. Click to select another."
                                        : "Select Element for Agents",
                         self->picking ? "cancel" : self->picked ? "check" : "scope");
    if (self->picking || self->picked)
      pick.tint = 1;
  }
  if (end >= floorX + 28 && !self->tools)
    right("tools", "Developer Tools (Ctrl+Shift+I)", "code");
  if (stacked || badge) {
    double room = stacked ? end - 10 : badge;
    auto rows = agentActivity(pane->anchor, 0);
    std::string detail, names;
    for (auto &row : rows) {
      detail += (detail.empty() ? "" : "\n") + row.detail;
      names += (names.empty() ? "" : " · ") + row.name;
    }
    bool busy = !rows.empty();
    std::string tip = busy ? detail + (rows.size() > 1 ? "\nChoose an agent to visit"
                                                        : "\nGo to this agent")
                           : "Focus Terminal (Ctrl+Alt+B) · All Moonship agents can access "
                             "these tabs";
    Button &status = button(busy ? "agents" : "terminal", tip, busy ? "sparkles" : "terminal",
                            room >= 94 ? "Terminal" : "", stacked ? 5 : statusX, room);
    if (busy) {
      // Keep the terminal number visible even in a narrow split.
      std::string suffix = rows.size() > 1 ? " +" + std::to_string(rows.size() - 1) : "";
      std::string text = "#" + std::to_string(rows[0].terminal) + suffix;
      for (const std::string &option : {rows.size() == 1 ? detail : names, rows[0].name + suffix})
        if (textWidth(pane->chrome, option) <= room - 36) {
          text = option;
          break;
        }
      status.title = text;
      status.rows = rows;
      status.tint = 1;
    }
  }
  if (stacked) {
    end = tabsEnd;
    y = 35;
  }
  if (width >= 140)
    right("new", "New Tab (Ctrl+T)", "plus");
  long capacity = MAX(1L, (long)((end - 25) / 104));
  if ((long)tabs.size() > capacity && end >= 76) {
    right("all", "All Tabs (Ctrl+Tab)", "chevron-down");
    capacity = MAX(1L, (long)((end - 25) / 104));
  }
  long count = MIN(capacity, (long)tabs.size());
  long index = 0;
  for (size_t i = 0; i < tabs.size(); i++)
    if (tabs[i] == self)
      index = (long)i;
  long first = MAX(0L, index - count + 1);
  double w = MIN(240.0, floor((end - 25) / MAX(1L, count)));
  for (long j = 0; j < count && w >= 20; j++) {
    P page = tabs[first + j];
    std::string name = tabName(page);
    std::string tip = name + "\n" + page->address;
    auto actors = agentActivity(page->anchor, page->number);
    std::string last = lastAgent(page);
    if (!actors.empty())
      for (auto &row : actors)
        tip += "\n" + row.detail;
    else if (!last.empty())
      tip += "\nLast access by " + last;
    Button &b = button("tab-" + std::to_string(page->number), tip,
                       actors.empty() ? "globe" : "sparkles", w > 62 ? name : "", 25 + j * w,
                       w - 2);
    b.tab = page;
    b.chosen = page == self;
  }
  // The address row. Chrome draws these inside its own windows.
  double row = tall + (kToolbar - 28) / 2.0;
  auto nav = [&](const char *key, const char *tip, const char *icon, double x, bool enabled) {
    Button b;
    b.id = key;
    b.label = tip;
    b.icon = icon;
    b.x = x;
    b.y = row;
    b.w = 28;
    b.enabled = enabled;
    out.push_back(b);
  };
  nav("back", "Back (Alt+Left)", "back", 6, self->back);
  nav("forward", "Forward (Alt+Right)", "forward", 36, self->forward);
  if (self->loading)
    nav("stop", "Stop Loading", "close", 66, true);
  else
    nav("reload", "Reload (Ctrl+R)", "reload", 66, true);
  pane->buttons.swap(out);
  if (pane->chrome)
    gtk_widget_queue_draw(pane->chrome);
}

static const Button *buttonAt(Pane *pane, double x, double y) {
  for (auto &b : pane->buttons)
    if (x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h)
      return &b;
  return nullptr;
}

static void drawChrome(Pane *pane, GtkSnapshot *snapshot, int width, int height) {
  P page = pane->page;
  if (!page || width < 1 || height < 1)
    return;
  graphene_rect_t bounds = GRAPHENE_RECT_INIT(0, 0, (float)width, (float)height);
  cairo_t *cr = gtk_snapshot_append_cairo(snapshot, &bounds);
  cairo_set_source_rgb(cr, stripColor[0], stripColor[1], stripColor[2]);
  rounded(cr, 0, 0, width, height + 10, 10);
  cairo_save(cr);
  cairo_rectangle(cr, 0, 0, width, height);
  cairo_clip(cr);
  cairo_fill(cr);
  cairo_restore(cr);
  // The handle that drags the pane to a split or the sidebar.
  ink(cr, 0.55);
  for (int row = -1; row <= 1; row++)
    for (int col = 0; col < 2; col++) {
      cairo_arc(cr, 10.25 + col * 5, 17.75 + row * 5, 1.25, 0, 2 * G_PI);
      cairo_fill(cr);
    }
  for (auto &b : pane->buttons) {
    bool down = pane->pressed == b.id, hot = pane->hot == b.id && b.enabled;
    if (down || hot || b.chosen || b.tint) {
      tinted(cr, b.tint ? b.tint : b.chosen ? 1 : 0, down ? 0.24 : hot ? 0.17 : 0.115);
      rounded(cr, b.x + 1, b.y + 1, b.w - 2, b.h - 2, 7);
      cairo_fill(cr);
    }
    double strength = !b.enabled ? 0.28 : b.chosen || b.tint == 1 ? 0.92 : 0.62;
    bool titled = !b.title.empty();
    double ix = titled ? b.x + 8 : b.x + (b.w - 16) / 2;
    if (!b.icon.empty()) {
      tinted(cr, b.tint == 2 || b.tint == 3 ? b.tint : 0, strength);
      drawIcon(cr, b.icon, ix, b.y + (b.h - 16) / 2, 16);
    }
    if (titled) {
      double left = b.icon.empty() ? b.x + 7 : ix + 21;
      double room = b.x + b.w - 7 - left;
      if (room > 6) {
        PangoLayout *layout = label(pane->chrome, b.title, 12, true);
        pango_layout_set_width(layout, (int)(room * PANGO_SCALE));
        pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_END);
        int h = 0;
        pango_layout_get_pixel_size(layout, nullptr, &h);
        tinted(cr, b.tint == 2 ? 2 : 0, strength);
        cairo_move_to(cr, left, b.y + (b.h - h) / 2.0);
        pango_cairo_show_layout(cr, layout);
        g_object_unref(layout);
      }
    }
  }
  ink(cr, 0.1);
  cairo_rectangle(cr, 0, height - 1, width, 1);
  cairo_fill(cr);
  cairo_destroy(cr);
}

std::vector<MenuItem> browserMenu(const P &self) {
  std::vector<MenuItem> m;
  auto item = [&](const std::string &title, const char *op) {
    MenuItem i;
    i.label = title;
    i.action = op;
    std::weak_ptr<Page> weak = self;
    std::string action = op;
    i.run = [weak, action] {
      if (P page = weak.lock())
        page->perform(action);
    };
    m.push_back(i);
  };
  auto separator = [&] {
    MenuItem i;
    i.separator = true;
    m.push_back(i);
  };
  item("Focus Terminal   Ctrl+Alt+B", "terminal");
  item(self->standalone ? "Return to Terminal Split"
       : self->zoomed   ? "Restore Split"
                        : "Zoom Browser Pane",
       "zoom");
  item("Hide Browser Pane   Ctrl+Shift+B", "hide");
  separator();
  if (!self->standalone)
    item("Move to Tab", "detach");
  item("Move Left", "left");
  item("Move Right", "right");
  item("Move Above", "above");
  item("Move Below", "below");
  if (!self->standalone)
    item("Reset Split", "reset");
  separator();
  if (self->back)
    item("Back   Alt+Left", "back");
  if (self->forward)
    item("Forward   Alt+Right", "forward");
  item("Reload   Ctrl+R", "reload");
  if (webURL(self->address)) {
    item("Copy Address", "copy");
    item("Open in Default Browser", "external");
  }
  item(self->picking ? "Cancel Element Selection" : "Select Element for Agents", "pick");
  separator();
  if (!captureBusy(self) && !captureDraft(self)) {
    item("Mark Up Screenshot   Ctrl+Shift+M", "annotate");
    item("Record Page  ·  60 s max", "record");
  }
  if (captureDraft(self))
    item("Review Capture…", "review");
  if (captureRecording(self))
    item("Stop Recording", "record");
  if (captureShared(self))
    item("Revoke Shared Capture", "unshare");
  separator();
  item("Preview 390 × 844", "phone");
  item("Preview 768 × 1024", "tablet");
  item("Use Pane Size", "fit");
  if (!self->tools)
    item("Developer Tools   Ctrl+Shift+I", "tools");
  separator();
  item("Manage Extensions…", "manage-extensions");
  item("Visit Chrome Web Store…", "visit-store");
  if (browserTesting())
    item("Close Extensions", "close-admin");
  separator();
  if (hasClosedTab(self->anchor))
    item("Reopen Closed Tab   Ctrl+Shift+T", "reopen");
  item("Save Tabs…", "save-tabs");
  item("Restore Saved Tabs", "restore-tabs");
  item("Forget Saved Tabs", "forget-tabs");
  separator();
  item("New Tab   Ctrl+T", "new");
  item("Close Tab   Ctrl+W", "close");
  return m;
}

namespace {
struct MenuRun {
  std::vector<MenuItem> items;
  std::function<void(bool)> closed;
  bool chose = false;
};
void menuChosen(GSimpleAction *action, GVariant *, gpointer data) {
  MenuRun *run = (MenuRun *)data;
  size_t index = GPOINTER_TO_SIZE(g_object_get_data(G_OBJECT(action), "moonship-index"));
  if (index >= run->items.size() || !run->items[index].run)
    return;
  run->chose = true;
  // Let the menu close before its action moves the keyboard.
  soon(run->items[index].run);
}
void menuClosed(GtkPopover *popover, gpointer data) {
  MenuRun *run = (MenuRun *)data;
  g_object_ref(popover);
  soon([run, popover] {
    if (run->closed)
      run->closed(run->chose);
    if (gtk_widget_get_parent(GTK_WIDGET(popover)))
      gtk_widget_unparent(GTK_WIDGET(popover));
    g_object_unref(popover);
    delete run;
  });
}
} // namespace

void popupMenu(GtkWidget *widget, double x, double y, const std::vector<MenuItem> &items,
               std::function<void(bool)> closed) {
  if (browserTesting() || !widget || !gtk_widget_get_mapped(widget) || items.empty()) {
    if (closed)
      closed(false);
    return;
  }
  MenuRun *run = new MenuRun{items, std::move(closed)};
  GMenu *menu = g_menu_new(), *section = g_menu_new();
  GSimpleActionGroup *actions = g_simple_action_group_new();
  for (size_t i = 0; i < items.size(); i++) {
    const MenuItem &item = items[i];
    if (item.separator) {
      g_menu_append_section(menu, nullptr, G_MENU_MODEL(section));
      g_object_unref(section);
      section = g_menu_new();
      continue;
    }
    std::string name = "i" + std::to_string(i);
    GSimpleAction *action =
        item.checked ? g_simple_action_new_stateful(name.c_str(), nullptr,
                                                    g_variant_new_boolean(TRUE))
                     : g_simple_action_new(name.c_str(), nullptr);
    g_simple_action_set_enabled(action, !item.disabled);
    g_object_set_data(G_OBJECT(action), "moonship-index", GSIZE_TO_POINTER(i));
    g_signal_connect(action, "activate", G_CALLBACK(menuChosen), run);
    g_action_map_add_action(G_ACTION_MAP(actions), G_ACTION(action));
    g_object_unref(action);
    g_menu_append(section, item.label.c_str(), ("m." + name).c_str());
  }
  g_menu_append_section(menu, nullptr, G_MENU_MODEL(section));
  g_object_unref(section);
  GtkWidget *popover = gtk_popover_menu_new_from_model(G_MENU_MODEL(menu));
  g_object_unref(menu);
  gtk_widget_insert_action_group(popover, "m", G_ACTION_GROUP(actions));
  g_object_unref(actions);
  gtk_widget_set_parent(popover, widget);
  GdkRectangle at = {(int)x, (int)y, 1, 1};
  gtk_popover_set_pointing_to(GTK_POPOVER(popover), &at);
  gtk_popover_set_has_arrow(GTK_POPOVER(popover), FALSE);
  gtk_popover_set_position(GTK_POPOVER(popover), GTK_POS_BOTTOM);
  gtk_widget_set_halign(popover, GTK_ALIGN_START);
  g_signal_connect(popover, "closed", G_CALLBACK(menuClosed), run);
  gtk_popover_popup(GTK_POPOVER(popover));
}

static void pressButton(Pane *pane, const Button &pressed) {
  P page = pane->page;
  if (!page || !pressed.enabled)
    return;
  Button b = pressed;
  if (b.id == "more") {
    popupMenu(pane->chrome, b.x, b.y + b.h + 3, browserMenu(page));
  } else if (b.id == "all") {
    std::vector<MenuItem> items;
    for (auto &tab : group(pane->anchor)) {
      MenuItem item;
      item.label = tabName(tab);
      item.checked = tab == page;
      std::weak_ptr<Page> weak = tab;
      item.run = [weak] {
        if (P tab = weak.lock())
          tab->activate(true);
      };
      items.push_back(item);
    }
    popupMenu(pane->chrome, b.x, b.y + b.h + 3, items);
  } else if (b.id == "agents") {
    if (b.rows.size() == 1 || browserTesting()) {
      if (!b.rows.empty())
        page->visitAgent(b.rows[0].terminal);
      return;
    }
    std::vector<MenuItem> items;
    for (auto &row : b.rows) {
      MenuItem item;
      item.label = row.detail;
      unsigned terminal = row.terminal;
      std::weak_ptr<Page> weak = page;
      item.run = [weak, terminal] {
        if (P page = weak.lock())
          page->visitAgent(terminal);
      };
      items.push_back(item);
    }
    popupMenu(pane->chrome, b.x, b.y + b.h + 3, items);
  } else if (b.tab) {
    b.tab->activate(true);
  } else {
    page->perform(b.id);
  }
}

// ---- Keys ---------------------------------------------------------------

namespace {
enum {
  FlagCaps = 1,
  FlagShift = 2,
  FlagControl = 4,
  FlagAlt = 8,
  FlagLeft = 16,
  FlagMiddle = 32,
  FlagRight = 64,
  FlagCommand = 128,
  FlagNumLock = 256,
  FlagKeypad = 512,
  FlagIsLeft = 1024,
  FlagIsRight = 2048
};
unsigned flags(GdkModifierType state) {
  unsigned f = 0;
  if (state & GDK_LOCK_MASK)
    f |= FlagCaps;
  if (state & GDK_SHIFT_MASK)
    f |= FlagShift;
  if (state & GDK_CONTROL_MASK)
    f |= FlagControl;
  if (state & GDK_ALT_MASK)
    f |= FlagAlt;
  if (state & (GDK_SUPER_MASK | GDK_META_MASK))
    f |= FlagCommand;
  return f;
}
// A US key by its position, for layouts whose letters are not Latin.
int physical(guint keycode) {
  static const char *rows[] = {"1234567890", "QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"};
  static const guint starts[] = {10, 24, 38, 52};
  for (int row = 0; row < 4; row++)
    if (keycode >= starts[row] && keycode < starts[row] + strlen(rows[row]))
      return rows[row][keycode - starts[row]];
  switch (keycode) {
    case 20: return 189;
    case 21: return 187;
    case 34: return 219;
    case 35: return 221;
    case 47: return 186;
    case 48: return 222;
    case 49: return 192;
    case 51: return 220;
    case 59: return 188;
    case 60: return 190;
    case 61: return 191;
    case 94: return 226;
    default: return 0;
  }
}
int virtualKey(guint keyval, guint keycode, unsigned &extra) {
  if (keyval >= GDK_KEY_F1 && keyval <= GDK_KEY_F24)
    return 112 + (keyval - GDK_KEY_F1);
  if (keyval >= GDK_KEY_KP_0 && keyval <= GDK_KEY_KP_9) {
    extra |= FlagKeypad;
    return 96 + (keyval - GDK_KEY_KP_0);
  }
  switch (keyval) {
    case GDK_KEY_BackSpace: return 8;
    case GDK_KEY_Tab:
    case GDK_KEY_ISO_Left_Tab: return 9;
    case GDK_KEY_Clear: return 12;
    case GDK_KEY_KP_Enter: extra |= FlagKeypad; return 13;
    case GDK_KEY_Return: return 13;
    case GDK_KEY_Shift_L: extra |= FlagIsLeft; return 16;
    case GDK_KEY_Shift_R: extra |= FlagIsRight; return 16;
    case GDK_KEY_Control_L: extra |= FlagIsLeft; return 17;
    case GDK_KEY_Control_R: extra |= FlagIsRight; return 17;
    case GDK_KEY_Alt_L: extra |= FlagIsLeft; return 18;
    case GDK_KEY_Alt_R: extra |= FlagIsRight; return 18;
    case GDK_KEY_ISO_Level3_Shift: return 225;
    case GDK_KEY_Pause: return 19;
    case GDK_KEY_Caps_Lock: return 20;
    case GDK_KEY_Escape: return 27;
    case GDK_KEY_space: return 32;
    case GDK_KEY_KP_Page_Up: extra |= FlagKeypad; return 33;
    case GDK_KEY_Page_Up: return 33;
    case GDK_KEY_KP_Page_Down: extra |= FlagKeypad; return 34;
    case GDK_KEY_Page_Down: return 34;
    case GDK_KEY_KP_End: extra |= FlagKeypad; return 35;
    case GDK_KEY_End: return 35;
    case GDK_KEY_KP_Home: extra |= FlagKeypad; return 36;
    case GDK_KEY_Home: return 36;
    case GDK_KEY_KP_Left: extra |= FlagKeypad; return 37;
    case GDK_KEY_Left: return 37;
    case GDK_KEY_KP_Up: extra |= FlagKeypad; return 38;
    case GDK_KEY_Up: return 38;
    case GDK_KEY_KP_Right: extra |= FlagKeypad; return 39;
    case GDK_KEY_Right: return 39;
    case GDK_KEY_KP_Down: extra |= FlagKeypad; return 40;
    case GDK_KEY_Down: return 40;
    case GDK_KEY_Print: return 44;
    case GDK_KEY_KP_Insert: extra |= FlagKeypad; return 45;
    case GDK_KEY_Insert: return 45;
    case GDK_KEY_KP_Delete: extra |= FlagKeypad; return 46;
    case GDK_KEY_Delete: return 46;
    case GDK_KEY_Super_L:
    case GDK_KEY_Meta_L: return 91;
    case GDK_KEY_Super_R:
    case GDK_KEY_Meta_R: return 92;
    case GDK_KEY_Menu: return 93;
    case GDK_KEY_KP_Multiply: extra |= FlagKeypad; return 106;
    case GDK_KEY_KP_Add: extra |= FlagKeypad; return 107;
    case GDK_KEY_KP_Separator: extra |= FlagKeypad; return 108;
    case GDK_KEY_KP_Subtract: extra |= FlagKeypad; return 109;
    case GDK_KEY_KP_Decimal: extra |= FlagKeypad; return 110;
    case GDK_KEY_KP_Divide: extra |= FlagKeypad; return 111;
    case GDK_KEY_Num_Lock: return 144;
    case GDK_KEY_Scroll_Lock: return 145;
    case GDK_KEY_semicolon:
    case GDK_KEY_colon: return 186;
    case GDK_KEY_equal:
    case GDK_KEY_plus: return 187;
    case GDK_KEY_comma:
    case GDK_KEY_less: return 188;
    case GDK_KEY_minus:
    case GDK_KEY_underscore: return 189;
    case GDK_KEY_period:
    case GDK_KEY_greater: return 190;
    case GDK_KEY_slash:
    case GDK_KEY_question: return 191;
    case GDK_KEY_grave:
    case GDK_KEY_asciitilde: return 192;
    case GDK_KEY_bracketleft:
    case GDK_KEY_braceleft: return 219;
    case GDK_KEY_backslash:
    case GDK_KEY_bar: return 220;
    case GDK_KEY_bracketright:
    case GDK_KEY_braceright: return 221;
    case GDK_KEY_apostrophe:
    case GDK_KEY_quotedbl: return 222;
  }
  guint lower = gdk_keyval_to_lower(keyval);
  if (lower >= 'a' && lower <= 'z')
    return 'A' + (lower - 'a');
  if (lower >= '0' && lower <= '9')
    return lower;
  return physical(keycode);
}
void sendKey(const P &page, int type, int code, guint keycode, unsigned modifiers, char16_t typed,
             char16_t plain) {
  if (!page || !page->host)
    return;
  cef_key_event_t event = {};
  event.size = sizeof(event);
  event.type = (cef_key_event_type_t)type;
  event.modifiers = modifiers;
  event.windows_key_code = code;
  event.native_key_code = (int)keycode;
  event.is_system_key = 0;
  event.character = typed;
  event.unmodified_character = plain;
  page->host->send_key_event(page->host, &event);
}

void focusWeb(Pane *pane) {
  if (pane->web && !browserTesting())
    gtk_widget_grab_focus(pane->web);
}
void leaveFind(Pane *pane) {
  if (!pane->finding)
    return;
  pane->finding = false;
  if (pane->page)
    pane->page->stopFinding();
  gtk_entry_set_placeholder_text(GTK_ENTRY(pane->entry), "Search or enter address");
}
void enterFind(Pane *pane) {
  if (!pane->page)
    return;
  pane->finding = true;
  pane->syncing = true;
  gtk_editable_set_text(GTK_EDITABLE(pane->entry), "");
  pane->syncing = false;
  gtk_entry_set_placeholder_text(GTK_ENTRY(pane->entry), "Find in page");
  if (!browserTesting())
    gtk_widget_grab_focus(pane->entry);
}

// These would otherwise reach the page, or nothing at all. The translated
// symbol comes first: the US equals key types a minus on Turkish Q.
bool shortcut(Pane *pane, guint keyval, guint keycode, GdkModifierType state, bool inWeb) {
  P page = pane->page;
  if (!page || !page->host)
    return false;
  unsigned held = state & (GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  guint key = gdk_keyval_to_lower(keyval);
  if (key > 127 && physical(keycode) && physical(keycode) < 128)
    key = g_ascii_tolower(physical(keycode));
  const unsigned control = GDK_CONTROL_MASK, shift = GDK_SHIFT_MASK, alt = GDK_ALT_MASK;
  if (!held && keyval == GDK_KEY_Escape && page->picking && inWeb) {
    page->stopPicking();
    return true;
  }
  if (!held && keyval == GDK_KEY_F5) {
    page->browser->reload(page->browser);
    return true;
  }
  if (keyval == GDK_KEY_F12 && !held) {
    page->inspect();
    return true;
  }
  if (held == alt && (keyval == GDK_KEY_Left || keyval == GDK_KEY_Right)) {
    page->perform(keyval == GDK_KEY_Left ? "back" : "forward");
    return true;
  }
  bool tab = keyval == GDK_KEY_Tab || keyval == GDK_KEY_ISO_Left_Tab;
  if (tab && (held == control || held == (control | shift))) {
    selectPage(page);
    switchPage(held & shift ? -1 : 1);
    return true;
  }
  if (held == control && (keyval == GDK_KEY_Page_Up || keyval == GDK_KEY_Page_Down)) {
    selectPage(page);
    switchPage(keyval == GDK_KEY_Page_Up ? -1 : 1);
    return true;
  }
  if (held == control) {
    if (key >= '1' && key <= '9') {
      auto tabs = group(page->anchor);
      size_t i = key == '9' ? tabs.size() - 1 : key - '1';
      if (i < tabs.size())
        tabs[i]->activate(true);
      return true;
    }
    switch (key) {
      case 'l': page->focusLocation(); return true;
      case 'f': enterFind(pane); return true;
      case 'g':
        if (pane->finding)
          page->find(gtk_editable_get_text(GTK_EDITABLE(pane->entry)), true, true);
        return true;
      case '=':
      case '+': page->zoom(1); return true;
      case '-': page->zoom(-1); return true;
      case '0': page->zoom(0); return true;
      case 'w': page->requestClose(); return true;
      case 't': page->newTab(); return true;
      case 'r': page->browser->reload(page->browser); return true;
      case '[': page->perform("back"); return true;
      case ']': page->perform("forward"); return true;
    }
    if (keyval == GDK_KEY_F5) {
      page->browser->reload_ignore_cache(page->browser);
      return true;
    }
  }
  if (held == (control | shift)) {
    if (keyval == GDK_KEY_Return || keyval == GDK_KEY_KP_Enter) {
      page->perform("zoom");
      return true;
    }
    switch (key) {
      case 't': page->perform("reopen"); return true;
      case 'm': page->perform("annotate"); return true;
      case 'b': hidePane(page); return true;
      case 'g':
        if (pane->finding)
          page->find(gtk_editable_get_text(GTK_EDITABLE(pane->entry)), false, true);
        return true;
      case 'r': page->browser->reload_ignore_cache(page->browser); return true;
      case 'i': page->inspect(); return true;
      case '=':
      case '+': page->zoom(1); return true;
    }
  }
  if (held == (control | alt) || held == (control | alt | shift)) {
    if (key == 'b') {
      page->perform("terminal");
      return true;
    }
    if (key == 'i') {
      page->inspect();
      return true;
    }
    PaneAction direction = keyval == GDK_KEY_Left    ? FocusLeft
                           : keyval == GDK_KEY_Right ? FocusRight
                           : keyval == GDK_KEY_Down  ? FocusBelow
                           : keyval == GDK_KEY_Up    ? FocusAbove
                                                     : (PaneAction)0;
    if (direction) {
      ::pane(page->anchor, direction);
      return true;
    }
  }
  return false;
}

gboolean rootKey(GtkEventControllerKey *controller, guint keyval, guint keycode,
                 GdkModifierType state, gpointer data) {
  Pane *pane = (Pane *)data;
  GtkWidget *focus = gtk_root_get_focus(gtk_widget_get_root(pane->root));
  bool inWeb = focus == pane->web;
  if (shortcut(pane, keyval, keycode, state, inWeb))
    return TRUE;
  // The App's command palette stays one chord away from a page.
  unsigned held = state & (GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  if (held == (GDK_CONTROL_MASK | GDK_SHIFT_MASK) && gdk_keyval_to_lower(keyval) == 'p') {
    GtkWidget *terminal = gtk_overlay_get_child(GTK_OVERLAY(browserOverlay()));
    if (terminal)
      return gtk_event_controller_key_forward(controller, terminal);
  }
  return FALSE;
}

void typeText(Pane *pane, const std::string &typed, int code, guint keycode, unsigned modifiers) {
  P page = pane->page;
  std::u16string units = wide(typed);
  if (units.size() == 1) {
    sendKey(page, KEYEVENT_RAWKEYDOWN, code ? code : 229, keycode, modifiers, units[0], units[0]);
    sendKey(page, KEYEVENT_CHAR, units[0], keycode, modifiers, units[0], units[0]);
  } else if (!units.empty() && page->host) {
    cef_range_t none = {UINT32_MAX, UINT32_MAX};
    page->host->ime_commit_text(page->host, Wide(typed), &none, 0);
  }
}
gboolean webKeyPressed(GtkEventControllerKey *controller, guint keyval, guint keycode,
                       GdkModifierType state, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host)
    return FALSE;
  selectPage(page);
  unsigned extra = 0;
  int code = virtualKey(keyval, keycode, extra);
  unsigned modifiers = flags(state) | extra | pane->held;
  unsigned held = state & (GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  guint key = gdk_keyval_to_lower(keyval);
  if (browserBridged() && held == GDK_CONTROL_MASK && key == 'v') {
    pasteClipboard(page);
    return TRUE;
  }
  GdkEvent *event = gtk_event_controller_get_current_event(GTK_EVENT_CONTROLLER(controller));
  pane->committed.clear();
  pane->filtering = true;
  bool consumed = event && gtk_im_context_filter_keypress(pane->im, event);
  pane->filtering = false;
  if (consumed) {
    if (!pane->committed.empty())
      typeText(pane, pane->committed, code, keycode, modifiers);
    pane->committed.clear();
    assistCapture();
    return TRUE;
  }
  gunichar typed = keyval == GDK_KEY_Return || keyval == GDK_KEY_KP_Enter
                       ? '\r'
                       : gdk_keyval_to_unicode(keyval);
  bool chord = held & (GDK_CONTROL_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  char16_t unit = typed && typed < 0x10000 && !g_unichar_iscntrl(typed) ? (char16_t)typed : 0;
  if (typed == '\r')
    unit = '\r';
  sendKey(page, KEYEVENT_RAWKEYDOWN, code, keycode, modifiers, chord ? 0 : unit, unit);
  if (unit && !chord)
    sendKey(page, KEYEVENT_CHAR, unit, keycode, modifiers, unit, unit);
  if (browserBridged() && held == GDK_CONTROL_MASK && (key == 'c' || key == 'x'))
    exportSelection(page);
  assistCapture();
  return TRUE;
}
void webKeyReleased(GtkEventControllerKey *controller, guint keyval, guint keycode,
                    GdkModifierType state, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host)
    return;
  GdkEvent *event = gtk_event_controller_get_current_event(GTK_EVENT_CONTROLLER(controller));
  if (event)
    gtk_im_context_filter_keypress(pane->im, event);
  unsigned extra = 0;
  int code = virtualKey(keyval, keycode, extra);
  sendKey(page, KEYEVENT_KEYUP, code, keycode, flags(state) | extra | pane->held, 0, 0);
}
void imeCommit(GtkIMContext *, const char *str, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host || !str)
    return;
  if (pane->filtering && !pane->composing) {
    pane->committed += str;
    return;
  }
  pane->composing = false;
  cef_range_t none = {UINT32_MAX, UINT32_MAX};
  page->host->ime_commit_text(page->host, Wide(str), &none, 0);
  assistCapture();
}
void imePreedit(GtkIMContext *im, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host)
    return;
  char *str = nullptr;
  int cursor = 0;
  gtk_im_context_get_preedit_string(im, &str, nullptr, &cursor);
  if (str && *str) {
    pane->composing = true;
    std::u16string units = wide(str);
    const char *at = g_utf8_offset_to_pointer(str, CLAMP(cursor, 0, (int)g_utf8_strlen(str, -1)));
    uint32_t caret = (uint32_t)wide(std::string(str, at - str)).size();
    cef_composition_underline_t line = {};
    line.size = sizeof(line);
    line.range = cef_range_t{0, (uint32_t)units.size()};
    line.color = 0xff000000;
    cef_range_t none = {UINT32_MAX, UINT32_MAX}, selection = {caret, caret};
    page->host->ime_set_composition(page->host, Wide(str), 1, &line, &none, &selection);
  } else if (pane->composing) {
    pane->composing = false;
    page->host->ime_cancel_composition(page->host);
  }
  g_free(str);
  assistCapture();
}

// ---- Pointer ------------------------------------------------------------

unsigned buttonFlag(guint button) {
  return button == 1 ? FlagLeft : button == 2 ? FlagMiddle : button == 3 ? FlagRight : 0;
}
cef_mouse_event_t mouse(Pane *pane, double x, double y, GdkModifierType state) {
  cef_mouse_event_t event;
  event.x = (int)floor(x);
  event.y = (int)floor(y);
  event.modifiers = flags(state) | pane->held;
  return event;
}
void stopFling(Pane *pane) {
  if (pane->fling && pane->web)
    gtk_widget_remove_tick_callback(pane->web, pane->fling);
  pane->fling = 0;
}
// One path for a real press and for the hidden test window.
void webPress(Pane *pane, guint button, int count, double x, double y, GdkModifierType state) {
  P page = pane->page;
  if (!page || !page->host)
    return;
  stopFling(pane);
  selectPage(page);
  ::pane(page->anchor, PaneFocus);
  if (!browserTesting()) {
    gtk_widget_grab_focus(pane->web);
    // A press ends a composition, as it does in a native field.
    if (pane->composing)
      gtk_im_context_reset(pane->im);
  }
  page->host->set_focus(page->host, 1);
  pane->pointerX = x;
  pane->pointerY = y;
  if (button == 8 || button == 9) {
    page->perform(button == 8 ? "back" : "forward");
    return;
  }
  if (button < 1 || button > 3)
    return;
  pane->held |= buttonFlag(button);
  cef_mouse_event_t event = mouse(pane, x, y, state);
  page->host->send_mouse_click_event(
      page->host, &event, button == 1 ? MBT_LEFT : button == 2 ? MBT_MIDDLE : MBT_RIGHT, 0,
      CLAMP(count, 1, 3));
  assistCapture();
}
void webRelease(Pane *pane, guint button, int count, double x, double y, GdkModifierType state) {
  P page = pane->page;
  if (button < 1 || button > 3 || !(pane->held & buttonFlag(button)))
    return;
  pane->held &= ~buttonFlag(button);
  if (!page || !page->host)
    return;
  cef_mouse_event_t event = mouse(pane, x, y, state);
  event.modifiers |= buttonFlag(button);
  page->host->send_mouse_click_event(
      page->host, &event, button == 1 ? MBT_LEFT : button == 2 ? MBT_MIDDLE : MBT_RIGHT, 1,
      CLAMP(count, 1, 3));
  assistCapture();
}
void webPressed(GtkGestureClick *gesture, int count, double x, double y, gpointer data) {
  Pane *pane = (Pane *)data;
  gtk_gesture_set_state(GTK_GESTURE(gesture), GTK_EVENT_SEQUENCE_CLAIMED);
  // GTK counts presses on this widget. An intervening terminal click
  // belongs to another widget, and must end this multi-click sequence.
  pane->clicks = std::min(count, pane->clicks + 1);
  webPress(pane, gtk_gesture_single_get_current_button(GTK_GESTURE_SINGLE(gesture)), pane->clicks, x, y,
           gtk_event_controller_get_current_event_state(GTK_EVENT_CONTROLLER(gesture)));
}
void webReleased(GtkGestureClick *gesture, int count, double x, double y, gpointer data) {
  Pane *pane = (Pane *)data;
  webRelease(pane, gtk_gesture_single_get_current_button(GTK_GESTURE_SINGLE(gesture)),
             std::min(count, pane->clicks), x, y,
             gtk_event_controller_get_current_event_state(GTK_EVENT_CONTROLLER(gesture)));
}
// A grab can end without a release. Chromium must not keep the button.
void webCancelled(GtkGesture *, GdkEventSequence *, gpointer data) {
  Pane *pane = (Pane *)data;
  for (guint button = 1; button <= 3; button++)
    if (pane->held & buttonFlag(button))
      webRelease(pane, button, 1, pane->pointerX, pane->pointerY, (GdkModifierType)0);
}
void webMotion(GtkEventControllerMotion *controller, double x, double y, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host || (x == pane->pointerX && y == pane->pointerY))
    return;
  pane->pointerX = x;
  pane->pointerY = y;
  cef_mouse_event_t event = mouse(
      pane, x, y, gtk_event_controller_get_current_event_state(GTK_EVENT_CONTROLLER(controller)));
  page->host->send_mouse_move_event(page->host, &event, 0);
}
void webLeave(GtkEventControllerMotion *, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host || pane->held)
    return;
  cef_mouse_event_t event = mouse(pane, pane->pointerX, pane->pointerY, (GdkModifierType)0);
  page->host->send_mouse_move_event(page->host, &event, 1);
}
void wheel(Pane *pane, double dx, double dy, GdkModifierType state) {
  P page = pane->page;
  if (!page || !page->host)
    return;
  // Chromium takes whole pixels. Carry the rest to the next event.
  pane->restX += dx;
  pane->restY += dy;
  int x = (int)pane->restX, y = (int)pane->restY;
  if (!x && !y)
    return;
  pane->restX -= x;
  pane->restY -= y;
  cef_mouse_event_t event = mouse(pane, pane->pointerX, pane->pointerY, state);
  page->host->send_mouse_wheel_event(page->host, &event, x, y);
  assistCapture();
}
gboolean webScroll(GtkEventControllerScroll *controller, double dx, double dy, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host)
    return FALSE;
  stopFling(pane);
  GdkModifierType state =
      gtk_event_controller_get_current_event_state(GTK_EVENT_CONTROLLER(controller));
  bool notch = gtk_event_controller_scroll_get_unit(controller) == GDK_SCROLL_UNIT_WHEEL;
  if ((state & GDK_CONTROL_MASK) && notch && dy != 0) {
    page->zoom(dy < 0 ? 1 : -1);
    return TRUE;
  }
  if ((state & GDK_SHIFT_MASK) && dx == 0) {
    dx = dy;
    dy = 0;
  }
  // One notch of a wheel is 53 pixels in Chromium on Linux.
  double unit = notch ? 53 : 1;
  wheel(pane, -dx * unit, -dy * unit, state);
  return TRUE;
}
gboolean flingStep(GtkWidget *, GdkFrameClock *clock, gpointer data) {
  Pane *pane = (Pane *)data;
  gint64 now = gdk_frame_clock_get_frame_time(clock);
  double elapsed = CLAMP((now - pane->flingTime) / 1000.0, 0.0, 50.0);
  pane->flingTime = now;
  wheel(pane, -pane->speedX * elapsed, -pane->speedY * elapsed, (GdkModifierType)0);
  double decay = exp(-elapsed / 325.0);
  pane->speedX *= decay;
  pane->speedY *= decay;
  if (fabs(pane->speedX) < 0.03 && fabs(pane->speedY) < 0.03) {
    pane->fling = 0;
    return G_SOURCE_REMOVE;
  }
  return G_SOURCE_CONTINUE;
}
// A touchpad keeps the page moving after the fingers leave it.
void webDecelerate(GtkEventControllerScroll *, double vx, double vy, gpointer data) {
  Pane *pane = (Pane *)data;
  stopFling(pane);
  if (!pane->page || (fabs(vx) < 0.1 && fabs(vy) < 0.1))
    return;
  pane->speedX = vx;
  pane->speedY = vy;
  pane->flingTime = g_get_monotonic_time();
  pane->fling = gtk_widget_add_tick_callback(pane->web, flingStep, pane, nullptr);
}
void webFocus(GtkEventControllerFocus *, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  gtk_im_context_focus_in(pane->im);
  if (page && page->host)
    page->host->set_focus(page->host, 1);
}
void webBlur(GtkEventControllerFocus *, gpointer data) {
  Pane *pane = (Pane *)data;
  pane->clicks = 0;
  P page = pane->page;
  gtk_im_context_reset(pane->im);
  gtk_im_context_focus_out(pane->im);
  if (page && page->host) {
    if (pane->composing)
      page->host->ime_cancel_composition(page->host);
    page->host->set_focus(page->host, 0);
  }
  pane->composing = false;
}
// The keyboard entered the pane. Its row in the Sidebar follows.
void rootFocus(GtkEventControllerFocus *, gpointer data) {
  Pane *pane = (Pane *)data;
  if (pane->page) {
    selectPage(pane->page);
    ::pane(pane->anchor, PaneFocus);
  }
}

// ---- The strip's pointer ------------------------------------------------

void chromeMotion(GtkEventControllerMotion *, double x, double y, gpointer data) {
  Pane *pane = (Pane *)data;
  const Button *b = buttonAt(pane, x, y);
  std::string hot = b ? b->id : "";
  if (hot != pane->hot) {
    pane->hot = hot;
    gtk_widget_queue_draw(pane->chrome);
  }
}
void chromeLeave(GtkEventControllerMotion *, gpointer data) {
  Pane *pane = (Pane *)data;
  if (!pane->hot.empty()) {
    pane->hot.clear();
    gtk_widget_queue_draw(pane->chrome);
  }
}
void chromePressed(GtkGestureClick *gesture, int, double x, double y, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  const Button *b = buttonAt(pane, x, y);
  guint button = gtk_gesture_single_get_current_button(GTK_GESTURE_SINGLE(gesture));
  if (!page)
    return;
  gtk_gesture_set_state(GTK_GESTURE(gesture), GTK_EVENT_SEQUENCE_CLAIMED);
  if (button == 3) {
    // Never close the selected page when a different tab was right-clicked.
    if (b && b->tab && !b->chosen) {
      std::weak_ptr<Page> weak = b->tab;
      MenuItem show, close;
      show.label = "Show Tab";
      show.run = [weak] {
        if (P tab = weak.lock())
          tab->activate(true);
      };
      close.label = "Close Tab";
      close.run = [weak] {
        if (P tab = weak.lock())
          tab->requestClose();
      };
      popupMenu(pane->chrome, x, y, {show, close});
    } else
      popupMenu(pane->chrome, x, y, browserMenu(page));
    return;
  }
  if (button == 2) {
    if (b && b->tab)
      b->tab->requestClose();
    return;
  }
  if (button == 1 && b && b->enabled) {
    pane->pressed = b->id;
    gtk_widget_queue_draw(pane->chrome);
  }
}
void chromeReleased(GtkGestureClick *gesture, int, double x, double y, gpointer data) {
  Pane *pane = (Pane *)data;
  if (gtk_gesture_single_get_current_button(GTK_GESTURE_SINGLE(gesture)) != 1)
    return;
  std::string pressed;
  pressed.swap(pane->pressed);
  gtk_widget_queue_draw(pane->chrome);
  const Button *b = buttonAt(pane, x, y);
  if (b && !pressed.empty() && b->id == pressed)
    pressButton(pane, *b);
}
gboolean chromeTip(GtkWidget *, int x, int y, gboolean keyboard, GtkTooltip *tip, gpointer data) {
  Pane *pane = (Pane *)data;
  const Button *b = keyboard ? nullptr : buttonAt(pane, x, y);
  if (!b || b->label.empty())
    return FALSE;
  gtk_tooltip_set_text(tip, b->label.c_str());
  GdkRectangle area = {(int)b->x, (int)b->y, (int)b->w, (int)b->h};
  gtk_tooltip_set_tip_area(tip, &area);
  return TRUE;
}

// ---- The address row ----------------------------------------------------

void entryActivated(GtkEntry *entry, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page)
    return;
  std::string typed = gtk_editable_get_text(GTK_EDITABLE(entry));
  if (pane->finding) {
    page->find(typed, true, true);
    return;
  }
  pane->edited = false;
  page->navigate(typed);
  focusWeb(pane);
}
void entryChanged(GtkEditable *editable, gpointer data) {
  Pane *pane = (Pane *)data;
  if (pane->syncing || !pane->page)
    return;
  if (pane->finding) {
    const char *needle = gtk_editable_get_text(editable);
    if (*needle)
      pane->page->find(needle, true, false);
    else
      pane->page->stopFinding();
    return;
  }
  pane->edited = true;
}
gboolean entryKey(GtkEventControllerKey *, guint keyval, guint, GdkModifierType state,
                  gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page)
    return FALSE;
  if (keyval == GDK_KEY_Escape) {
    leaveFind(pane);
    pane->edited = false;
    syncToolbar(page);
    focusWeb(pane);
    return TRUE;
  }
  if (pane->finding && (keyval == GDK_KEY_Return || keyval == GDK_KEY_KP_Enter) &&
      (state & GDK_SHIFT_MASK)) {
    page->find(gtk_editable_get_text(GTK_EDITABLE(pane->entry)), false, true);
    return TRUE;
  }
  return FALSE;
}
void entryBlur(GtkEventControllerFocus *, gpointer data) {
  Pane *pane = (Pane *)data;
  if (pane->finding || !pane->page)
    return;
  pane->edited = false;
  syncToolbar(pane->page);
}

void restyle() {
  if (!style) {
    style = gtk_css_provider_new();
    gtk_style_context_add_provider_for_display(gdk_display_get_default(),
                                               GTK_STYLE_PROVIDER(style),
                                               GTK_STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
  }
  const char *fg = dark() ? "255,255,255" : "0,0,0";
  char css[1400];
  g_snprintf(css, sizeof(css),
             "entry.moonship-address{min-height:28px;padding:0 10px;margin:0;border-radius:8px;"
             "border:1px solid rgba(%s,0.14);background:rgba(%s,0.08);background-image:none;"
             "color:rgba(%s,0.92);caret-color:rgba(%s,0.92);box-shadow:none;outline:none;"
             "font-size:13px;}"
             "entry.moonship-address:focus-within{border-color:#4f7dff;"
             "background:rgba(%s,0.04);outline:none;}"
             "entry.moonship-address>text>placeholder{color:rgba(%s,0.5);}"
             "entry.moonship-address>text>selection{background:rgba(79,125,255,0.45);"
             "color:rgba(%s,0.95);}",
             fg, fg, fg, fg, fg, fg, fg);
  gtk_css_provider_load_from_string(style, css);
}

void resizePage(const P &page, int width, int height) {
  double scale = paneScale();
  width = MAX(1, width);
  height = MAX(1, height);
  bool sized = page->width != width || page->height != height;
  bool scaled = page->scale != scale;
  page->width = width;
  page->height = height;
  page->scale = scale;
  if (!page->host)
    return;
  if (scaled)
    page->host->notify_screen_info_changed(page->host);
  if (sized || scaled)
    page->host->was_resized(page->host);
}

void drawWeb(Pane *pane, GtkSnapshot *snapshot, int width, int height) {
  P page = pane->page;
  graphene_rect_t all = GRAPHENE_RECT_INIT(0, 0, (float)width, (float)height);
  GdkRGBA white = {1, 1, 1, 1};
  gtk_snapshot_push_clip(snapshot, &all);
  if (!page || !page->texture) {
    gtk_snapshot_append_color(snapshot, &white, &all);
  } else {
    float w = (float)(page->pixelWidth / page->scale), h = (float)(page->pixelHeight / page->scale);
    if (w < width || h < height)
      gtk_snapshot_append_color(snapshot, &white, &all);
    graphene_rect_t area = GRAPHENE_RECT_INIT(0, 0, w, h);
    gtk_snapshot_append_texture(snapshot, page->texture, &area);
    if (page->popup && page->popupShown) {
      graphene_rect_t over =
          GRAPHENE_RECT_INIT((float)page->popupRect.x, (float)page->popupRect.y,
                             (float)page->popupRect.width, (float)page->popupRect.height);
      gtk_snapshot_append_texture(snapshot, page->popup, &over);
    }
  }
  if (page && !page->status.empty()) {
    gtk_snapshot_append_color(snapshot, &white, &all);
    cairo_t *cr = gtk_snapshot_append_cairo(snapshot, &all);
    PangoLayout *layout = gtk_widget_create_pango_layout(pane->web, page->status.c_str());
    pango_layout_set_width(layout, MAX(40, width - 48) * PANGO_SCALE);
    pango_layout_set_alignment(layout, PANGO_ALIGN_CENTER);
    pango_layout_set_wrap(layout, PANGO_WRAP_WORD_CHAR);
    int h = 0;
    pango_layout_get_pixel_size(layout, nullptr, &h);
    cairo_set_source_rgba(cr, 0, 0, 0, 0.62);
    cairo_move_to(cr, 24, MAX(12.0, (height - h) / 2.0));
    pango_cairo_show_layout(cr, layout);
    g_object_unref(layout);
    cairo_destroy(cr);
  }
  gtk_snapshot_pop(snapshot);
}

gboolean place(GtkOverlay *, GtkWidget *widget, GdkRectangle *allocation, gpointer) {
  for (auto &entry : panes)
    if (entry.second->root == widget) {
      *allocation = entry.second->frame;
      return TRUE;
    }
  return FALSE;
}
void rescale(GObject *, GParamSpec *, gpointer) {
  for (auto &entry : panes)
    if (entry.second->page)
      resizePage(entry.second->page, entry.second->page->width, entry.second->page->height);
}
// A window nobody can see needs no frames, and no recording.
void webMapped(GtkWidget *widget, gpointer data) {
  Pane *pane = (Pane *)data;
  P page = pane->page;
  if (!page || !page->host || browserTesting())
    return;
  bool shown = gtk_widget_get_mapped(widget);
  if (!shown)
    captureHide(page);
  if (shown != page->awake && (shown || !page->commands)) {
    page->awake = shown;
    page->host->was_hidden(page->host, !shown);
  }
  if (shown)
    resizePage(page, page->width, page->height);
}

Pane *makePane(unsigned anchor) {
  Pane *pane = new Pane;
  pane->anchor = anchor;
  Hooks *root = new Hooks;
  Hooks *chrome = new Hooks;
  Hooks *web = new Hooks;
  pane->root = areaNew(root);
  pane->chrome = areaNew(chrome);
  pane->web = areaNew(web);
  pane->entry = gtk_entry_new();
  gtk_widget_set_parent(pane->chrome, pane->root);
  gtk_widget_set_parent(pane->entry, pane->root);
  gtk_widget_set_parent(pane->web, pane->root);
  gtk_widget_set_overflow(pane->root, GTK_OVERFLOW_HIDDEN);
  gtk_widget_set_overflow(pane->web, GTK_OVERFLOW_HIDDEN);
  gtk_widget_set_focusable(pane->web, TRUE);
  gtk_widget_set_has_tooltip(pane->chrome, TRUE);
  gtk_widget_add_css_class(pane->entry, "moonship-address");
  gtk_entry_set_placeholder_text(GTK_ENTRY(pane->entry), "Search or enter address");
  gtk_entry_set_input_purpose(GTK_ENTRY(pane->entry), GTK_INPUT_PURPOSE_URL);
  gtk_accessible_update_property(GTK_ACCESSIBLE(pane->entry), GTK_ACCESSIBLE_PROPERTY_LABEL,
                                 "Address and search bar", -1);
  gtk_accessible_update_property(GTK_ACCESSIBLE(pane->chrome), GTK_ACCESSIBLE_PROPERTY_LABEL,
                                 "Browser tabs and pane controls", -1);

  // The root is never a target itself. A press between the tabs reaches
  // the Terminal view below, which drags the pane by its header.
  root->contains = [](double, double) { return false; };
  root->allocate = [pane](int width, int height) {
    P page = pane->page;
    int strip = page ? page->stripHeight : 36;
    int top = MIN(height, strip + kToolbar);
    GtkAllocation bar = {0, 0, width, top};
    gtk_widget_measure(pane->chrome, GTK_ORIENTATION_HORIZONTAL, -1, nullptr, nullptr, nullptr,
                       nullptr);
    gtk_widget_size_allocate(pane->chrome, &bar, -1);
    int minimum = 0, tall = 0;
    gtk_widget_measure(pane->entry, GTK_ORIENTATION_HORIZONTAL, -1, &minimum, nullptr, nullptr,
                       nullptr);
    gtk_widget_measure(pane->entry, GTK_ORIENTATION_VERTICAL, -1, &tall, nullptr, nullptr,
                       nullptr);
    tall = MAX(tall, 30);
    GtkAllocation field = {100, strip + (kToolbar - tall) / 2, MAX(minimum, width - 108), tall};
    gtk_widget_size_allocate(pane->entry, &field, -1);
    GtkAllocation view = {0, top, width, MAX(0, height - top)};
    gtk_widget_measure(pane->web, GTK_ORIENTATION_HORIZONTAL, -1, nullptr, nullptr, nullptr,
                       nullptr);
    gtk_widget_size_allocate(pane->web, &view, -1);
  };
  chrome->draw = [pane](GtkSnapshot *snapshot, int width, int height) {
    drawChrome(pane, snapshot, width, height);
  };
  chrome->contains = [pane](double x, double y) {
    P page = pane->page;
    if (!page || x < 0 || y < 0 || x >= pane->frame.width)
      return false;
    if (y >= page->stripHeight)
      return y < page->stripHeight + kToolbar;
    return buttonAt(pane, x, y) != nullptr;
  };
  web->draw = [pane](GtkSnapshot *snapshot, int width, int height) {
    drawWeb(pane, snapshot, width, height);
  };
  web->allocate = [pane](int width, int height) {
    if (pane->page && pane->page->attached && width > 0 && height > 0)
      resizePage(pane->page, width, height);
  };

  GtkEventController *keys = gtk_event_controller_key_new();
  gtk_event_controller_set_propagation_phase(keys, GTK_PHASE_CAPTURE);
  g_signal_connect(keys, "key-pressed", G_CALLBACK(rootKey), pane);
  gtk_widget_add_controller(pane->root, keys);
  GtkEventController *within = gtk_event_controller_focus_new();
  g_signal_connect(within, "enter", G_CALLBACK(rootFocus), pane);
  gtk_widget_add_controller(pane->root, within);

  GtkEventController *hover = gtk_event_controller_motion_new();
  g_signal_connect(hover, "motion", G_CALLBACK(chromeMotion), pane);
  g_signal_connect(hover, "leave", G_CALLBACK(chromeLeave), pane);
  gtk_widget_add_controller(pane->chrome, hover);
  GtkGesture *press = gtk_gesture_click_new();
  gtk_gesture_single_set_button(GTK_GESTURE_SINGLE(press), 0);
  g_signal_connect(press, "pressed", G_CALLBACK(chromePressed), pane);
  g_signal_connect(press, "released", G_CALLBACK(chromeReleased), pane);
  gtk_widget_add_controller(pane->chrome, GTK_EVENT_CONTROLLER(press));
  g_signal_connect(pane->chrome, "query-tooltip", G_CALLBACK(chromeTip), pane);

  g_signal_connect(pane->entry, "activate", G_CALLBACK(entryActivated), pane);
  g_signal_connect(pane->entry, "changed", G_CALLBACK(entryChanged), pane);
  GtkEventController *typing = gtk_event_controller_key_new();
  gtk_event_controller_set_propagation_phase(typing, GTK_PHASE_CAPTURE);
  g_signal_connect(typing, "key-pressed", G_CALLBACK(entryKey), pane);
  gtk_widget_add_controller(pane->entry, typing);
  GtkEventController *leaving = gtk_event_controller_focus_new();
  g_signal_connect(leaving, "leave", G_CALLBACK(entryBlur), pane);
  gtk_widget_add_controller(pane->entry, leaving);

  pane->im = gtk_im_multicontext_new();
  gtk_im_context_set_client_widget(pane->im, pane->web);
  g_signal_connect(pane->im, "commit", G_CALLBACK(imeCommit), pane);
  g_signal_connect(pane->im, "preedit-changed", G_CALLBACK(imePreedit), pane);
  GtkEventController *typed = gtk_event_controller_key_new();
  g_signal_connect(typed, "key-pressed", G_CALLBACK(webKeyPressed), pane);
  g_signal_connect(typed, "key-released", G_CALLBACK(webKeyReleased), pane);
  gtk_widget_add_controller(pane->web, typed);
  GtkGesture *click = gtk_gesture_click_new();
  gtk_gesture_single_set_button(GTK_GESTURE_SINGLE(click), 0);
  g_signal_connect(click, "pressed", G_CALLBACK(webPressed), pane);
  g_signal_connect(click, "released", G_CALLBACK(webReleased), pane);
  g_signal_connect(click, "cancel", G_CALLBACK(webCancelled), pane);
  gtk_widget_add_controller(pane->web, GTK_EVENT_CONTROLLER(click));
  GtkEventController *pointer = gtk_event_controller_motion_new();
  g_signal_connect(pointer, "motion", G_CALLBACK(webMotion), pane);
  g_signal_connect(pointer, "leave", G_CALLBACK(webLeave), pane);
  gtk_widget_add_controller(pane->web, pointer);
  GtkEventController *scroll = gtk_event_controller_scroll_new(
      (GtkEventControllerScrollFlags)(GTK_EVENT_CONTROLLER_SCROLL_BOTH_AXES |
                                      GTK_EVENT_CONTROLLER_SCROLL_KINETIC));
  g_signal_connect(scroll, "scroll", G_CALLBACK(webScroll), pane);
  g_signal_connect(scroll, "decelerate", G_CALLBACK(webDecelerate), pane);
  gtk_widget_add_controller(pane->web, scroll);
  GtkEventController *focus = gtk_event_controller_focus_new();
  g_signal_connect(focus, "enter", G_CALLBACK(webFocus), pane);
  g_signal_connect(focus, "leave", G_CALLBACK(webBlur), pane);
  gtk_widget_add_controller(pane->web, focus);
  g_signal_connect(pane->web, "map", G_CALLBACK(webMapped), pane);
  g_signal_connect(pane->web, "unmap", G_CALLBACK(webMapped), pane);

  gtk_widget_set_visible(pane->root, FALSE);
  gtk_overlay_add_overlay(GTK_OVERLAY(browserOverlay()), pane->root);
  panes[anchor] = pane;
  return pane;
}
} // namespace

// ---- What browser.cc asks of the view -----------------------------------

void installOverlay(GtkWidget *overlay) {
  g_signal_connect(overlay, "get-child-position", G_CALLBACK(place), nullptr);
  g_signal_connect(overlay, "notify::scale-factor", G_CALLBACK(rescale), nullptr);
  restyle();
}
GtkWindow *browserWindow() {
  GtkRoot *root = browserOverlay() ? gtk_widget_get_root(browserOverlay()) : nullptr;
  return root && GTK_IS_WINDOW(root) ? GTK_WINDOW(root) : nullptr;
}
double paneScale() {
  GtkWidget *overlay = browserOverlay();
  if (!overlay || browserTesting())
    return 1;
  GtkNative *native = gtk_widget_get_native(overlay);
  GdkSurface *surface = native ? gtk_native_get_surface(native) : nullptr;
  if (surface)
    return gdk_surface_get_scale(surface);
  return MAX(1, gtk_widget_get_scale_factor(overlay));
}
// Paint as often as the display shows. Chromium's default is 30 a second.
int paneRefresh() {
  GtkWidget *overlay = browserOverlay();
  GtkNative *native = overlay ? gtk_widget_get_native(overlay) : nullptr;
  GdkSurface *surface = native ? gtk_native_get_surface(native) : nullptr;
  GdkMonitor *monitor = surface ? gdk_display_get_monitor_at_surface(
                                      gdk_surface_get_display(surface), surface)
                                : nullptr;
  int rate = monitor ? (gdk_monitor_get_refresh_rate(monitor) + 500) / 1000 : 60;
  return CLAMP(rate ? rate : 60, 30, 120);
}
void showPane(const P &page, const GdkRectangle &frame) {
  Pane *pane = paneFor(page->anchor);
  if (!pane)
    pane = makePane(page->anchor);
  bool moved = memcmp(&pane->frame, &frame, sizeof(frame)) != 0;
  pane->frame = frame;
  if (pane->page != page) {
    if (pane->page)
      leavePane(pane->page);
    pane->page = page;
    pane->edited = false;
    leaveFind(pane);
    pane->held = 0;
    pane->composing = false;
    stopFling(pane);
  }
  page->attached = true;
  resizePage(page, frame.width, frame.height - page->stripHeight - kToolbar);
  if (!page->awake && page->host) {
    page->awake = true;
    page->host->was_hidden(page->host, 0);
  }
  if (!page->texture && page->host)
    page->host->invalidate(page->host, PET_VIEW);
  layoutStrip(pane);
  syncToolbar(page);
  setPageCursor(page);
  setPageTooltip(page);
  gtk_widget_set_opacity(pane->root, dragging ? 0.15 : 1);
  gtk_widget_set_can_target(pane->root, !dragging);
  if (!gtk_widget_get_visible(pane->root))
    gtk_widget_set_visible(pane->root, TRUE);
  if (moved) {
    gtk_widget_queue_allocate(pane->root);
    gtk_widget_queue_allocate(browserOverlay());
  }
  gtk_widget_queue_draw(pane->web);
}
void leavePane(const P &page) {
  bool shown = page->attached;
  page->attached = false;
  g_clear_object(&page->texture);
  g_clear_object(&page->popup);
  g_clear_pointer(&page->pixels, g_bytes_unref);
  page->pixelWidth = page->pixelHeight = 0;
  page->popupShown = false;
  if (shown && page->host) {
    page->host->set_focus(page->host, 0);
    if (!page->commands && page->awake) {
      page->awake = false;
      page->host->was_hidden(page->host, 1);
    }
  }
  Pane *pane = paneOf(page);
  if (!pane)
    return;
  pane->page = nullptr;
  pane->buttons.clear();
  pane->hot.clear();
  pane->pressed.clear();
  pane->held = 0;
  stopFling(pane);
  if (pane->composing)
    gtk_im_context_reset(pane->im);
  pane->composing = false;
  gtk_widget_set_visible(pane->root, FALSE);
}
void removePane(unsigned anchor) {
  Pane *pane = paneFor(anchor);
  if (!pane)
    return;
  panes.erase(anchor);
  stopFling(pane);
  if (pane->page)
    pane->page->attached = false;
  gtk_im_context_set_client_widget(pane->im, nullptr);
  g_signal_handlers_disconnect_by_data(pane->im, pane);
  GtkIMContext *im = pane->im;
  GtkWidget *root = pane->root;
  pane->root = pane->chrome = pane->entry = pane->web = nullptr;
  gtk_overlay_remove_overlay(GTK_OVERLAY(browserOverlay()), root);
  g_object_unref(im);
  // A handler of this pane may still be on the stack.
  soon([pane] { delete pane; });
}
void drawTabs(unsigned anchor) {
  Pane *pane = paneFor(anchor);
  if (pane && pane->page && pane->root)
    layoutStrip(pane);
}
bool paneAttached(const P &page) { return page && page->attached && paneOf(page); }
bool stripAttached(unsigned anchor) {
  Pane *pane = paneFor(anchor);
  return pane && pane->page && pane->root && gtk_widget_get_visible(pane->root);
}
int stripBarHeight(unsigned anchor) {
  Pane *pane = paneFor(anchor);
  return pane && pane->page ? pane->page->stripHeight : 0;
}
bool paneHasFocus(unsigned anchor) {
  Pane *pane = paneFor(anchor);
  GtkWindow *window = browserWindow();
  GtkWidget *focus = window ? gtk_window_get_focus(window) : nullptr;
  return pane && pane->root && focus &&
         (focus == pane->root || gtk_widget_is_ancestor(focus, pane->root));
}
bool terminalFocused() {
  GtkWindow *window = browserWindow();
  GtkWidget *focus = window ? gtk_window_get_focus(window) : nullptr;
  return browserOverlay() && focus == gtk_overlay_get_child(GTK_OVERLAY(browserOverlay()));
}
void focusPane(const P &page, bool location) {
  Pane *pane = paneOf(page);
  if (!pane || browserTesting())
    return;
  if (location) {
    gtk_widget_grab_focus(pane->entry);
    return;
  }
  gtk_widget_grab_focus(pane->web);
  if (page->host)
    page->host->set_focus(page->host, 1);
}
bool focusAddress(const P &page) {
  Pane *pane = paneOf(page);
  if (!pane)
    return false;
  leaveFind(pane);
  pane->edited = false;
  syncToolbar(page);
  if (!browserTesting()) {
    gtk_widget_grab_focus(pane->entry);
    gtk_editable_select_region(GTK_EDITABLE(pane->entry), 0, -1);
  }
  return true;
}
void redrawPage(const P &page) {
  Pane *pane = paneOf(page);
  if (pane && pane->web)
    gtk_widget_queue_draw(pane->web);
}
std::string locationText(const P &page) {
  Pane *pane = paneOf(page);
  return pane ? gtk_editable_get_text(GTK_EDITABLE(pane->entry)) : "";
}
// The row shows where the page is. Text the user is typing stays.
void syncToolbar(const P &page) {
  Pane *pane = paneOf(page);
  if (!pane)
    return;
  layoutStrip(pane);
  if (pane->finding || pane->edited)
    return;
  std::string shown = page->address == "about:blank" ? "" : page->address;
  if (shown != gtk_editable_get_text(GTK_EDITABLE(pane->entry))) {
    pane->syncing = true;
    gtk_editable_set_text(GTK_EDITABLE(pane->entry), shown.c_str());
    pane->syncing = false;
  }
}
void setPageCursor(const P &page) {
  Pane *pane = paneOf(page);
  if (pane)
    gtk_widget_set_cursor_from_name(pane->web, page->cursor.empty() ? "default"
                                                                    : page->cursor.c_str());
}
void setPageTooltip(const P &page) {
  Pane *pane = paneOf(page);
  if (pane)
    gtk_widget_set_tooltip_text(pane->web, page->tooltip.empty() ? nullptr
                                                                 : page->tooltip.c_str());
}
void imeRange(const P &page) {
  Pane *pane = paneOf(page);
  if (!pane)
    return;
  GdkRectangle caret = {page->caret.x, page->caret.y, MAX(1, page->caret.width),
                        MAX(1, page->caret.height)};
  gtk_im_context_set_cursor_location(pane->im, &caret);
}
void setPaneColor(double r, double g, double b) {
  stripColor[0] = CLAMP(r, 0.0, 1.0);
  stripColor[1] = CLAMP(g, 0.0, 1.0);
  stripColor[2] = CLAMP(b, 0.0, 1.0);
  restyle();
  for (auto &entry : panes)
    if (entry.second->chrome)
      gtk_widget_queue_draw(entry.second->chrome);
}
void paneColor(double &r, double &g, double &b) {
  r = stripColor[0];
  g = stripColor[1];
  b = stripColor[2];
}
// The App draws its drop preview below the pane. Let it show through, and
// let the pointer reach the App for the length of the drag.
void setPanesDragging(bool on) {
  dragging = on;
  for (auto &entry : panes)
    if (entry.second->root) {
      gtk_widget_set_opacity(entry.second->root, on ? 0.15 : 1);
      gtk_widget_set_can_target(entry.second->root, !on);
    }
}
bool panesDragging() { return dragging; }

// ---- Sheets and menus ---------------------------------------------------

void confirmSheet(const std::string &message, const std::string &detail, const std::string &accept,
                  std::function<void(bool)> done) {
  GtkAlertDialog *dialog = gtk_alert_dialog_new("%s", message.c_str());
  if (!detail.empty())
    gtk_alert_dialog_set_detail(dialog, detail.c_str());
  const char *buttons[] = {"Cancel", accept.c_str(), nullptr};
  gtk_alert_dialog_set_buttons(dialog, buttons);
  gtk_alert_dialog_set_cancel_button(dialog, 0);
  gtk_alert_dialog_set_default_button(dialog, 1);
  gtk_alert_dialog_set_modal(dialog, TRUE);
  gtk_alert_dialog_choose(
      dialog, browserWindow(), nullptr,
      [](GObject *source, GAsyncResult *result, gpointer data) {
        auto *done = (std::function<void(bool)> *)data;
        int chosen = gtk_alert_dialog_choose_finish(GTK_ALERT_DIALOG(source), result, nullptr);
        if (*done)
          (*done)(chosen == 1);
        delete done;
      },
      new std::function<void(bool)>(std::move(done)));
  g_object_unref(dialog);
}
void noticeSheet(const std::string &message, const std::string &detail) {
  GtkAlertDialog *dialog = gtk_alert_dialog_new("%s", message.c_str());
  if (!detail.empty())
    gtk_alert_dialog_set_detail(dialog, detail.c_str());
  gtk_alert_dialog_set_modal(dialog, TRUE);
  gtk_alert_dialog_show(dialog, browserWindow());
  g_object_unref(dialog);
}

void showContextMenu(const P &page, cef_context_menu_params_t *params, cef_menu_model_t *model,
                     cef_run_context_menu_callback_t *callback) {
  Pane *pane = paneOf(page);
  std::vector<MenuItem> items;
  size_t count = model->get_count(model);
  retainCEF(callback);
  for (size_t i = 0; i < count && pane; i++) {
    cef_menu_item_type_t type = model->get_type_at(model, i);
    MenuItem item;
    if (type == MENUITEMTYPE_SEPARATOR) {
      item.separator = true;
    } else if (type == MENUITEMTYPE_COMMAND || type == MENUITEMTYPE_CHECK) {
      std::string title = userFree(model->get_label_at(model, i));
      title.erase(std::remove(title.begin(), title.end(), '&'), title.end());
      int command = model->get_command_id_at(model, i);
      item.label = title;
      item.disabled = !model->is_enabled_at(model, i);
      item.run = [callback, command] { callback->cont(callback, command, EVENTFLAG_NONE); };
    } else
      continue;
    items.push_back(item);
  }
  if (!pane || items.empty()) {
    callback->cancel(callback);
    releaseCEF(callback);
    return;
  }
  popupMenu(pane->web, params->get_xcoord(params), params->get_ycoord(params), items,
            [callback](bool chose) {
              if (!chose)
                callback->cancel(callback);
              // The chosen item answers after the menu has closed.
              soon([callback] { releaseCEF(callback); });
            });
}

namespace {
struct Script {
  cef_jsdialog_callback_t *callback;
  GCancellable *cancel;
  GtkWidget *window = nullptr, *field = nullptr;
  int page = 0;
  bool done = false;
};
std::map<int, Script *> scripts;
void answerScript(Script *script, bool ok, const char *typed) {
  if (script->done)
    return;
  script->done = true;
  if (typed)
    script->callback->cont(script->callback, ok, Wide(typed));
  else
    script->callback->cont(script->callback, ok, nullptr);
  releaseCEF(script->callback);
  auto found = scripts.find(script->page);
  if (found != scripts.end() && found->second == script)
    scripts.erase(found);
  if (script->window)
    gtk_window_destroy(GTK_WINDOW(script->window));
  g_object_unref(script->cancel);
  assistPump();
  soon([script] { delete script; });
}
void promptAnswered(GtkWidget *button, gpointer data) {
  Script *script = (Script *)data;
  bool ok = g_object_get_data(G_OBJECT(button), "moonship-ok") != nullptr;
  std::string typed = gtk_editable_get_text(GTK_EDITABLE(script->field));
  answerScript(script, ok, ok ? typed.c_str() : nullptr);
}
gboolean promptClosed(GtkWindow *, gpointer data) {
  answerScript((Script *)data, false, nullptr);
  return TRUE;
}
} // namespace

// alert, confirm, prompt, then leaving and reloading a page with unsaved work.
void showScriptDialog(const P &page, int kind, const std::string &message, const std::string &value,
                      cef_jsdialog_callback_t *callback) {
  closeScriptDialog(page);
  Script *script = new Script{callback, g_cancellable_new()};
  script->page = page->number;
  retainCEF(callback);
  scripts[page->number] = script;
  std::string host = hostName(page->address);
  std::string title = host.empty() ? "This page says" : host + " says";
  if (kind == 2) {
    GtkWidget *window = gtk_window_new();
    script->window = window;
    gtk_window_set_title(GTK_WINDOW(window), title.c_str());
    gtk_window_set_transient_for(GTK_WINDOW(window), browserWindow());
    gtk_window_set_modal(GTK_WINDOW(window), TRUE);
    gtk_window_set_default_size(GTK_WINDOW(window), 420, -1);
    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    for (auto side : {gtk_widget_set_margin_top, gtk_widget_set_margin_bottom,
                      gtk_widget_set_margin_start, gtk_widget_set_margin_end})
      side(box, 18);
    GtkWidget *words = gtk_label_new(message.c_str());
    gtk_label_set_wrap(GTK_LABEL(words), TRUE);
    gtk_label_set_xalign(GTK_LABEL(words), 0);
    script->field = gtk_entry_new();
    gtk_editable_set_text(GTK_EDITABLE(script->field), value.c_str());
    gtk_entry_set_activates_default(GTK_ENTRY(script->field), TRUE);
    GtkWidget *row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    gtk_widget_set_halign(row, GTK_ALIGN_END);
    GtkWidget *cancel = gtk_button_new_with_label("Cancel"), *ok = gtk_button_new_with_label("OK");
    g_object_set_data(G_OBJECT(ok), "moonship-ok", ok);
    g_signal_connect(cancel, "clicked", G_CALLBACK(promptAnswered), script);
    g_signal_connect(ok, "clicked", G_CALLBACK(promptAnswered), script);
    g_signal_connect(window, "close-request", G_CALLBACK(promptClosed), script);
    gtk_box_append(GTK_BOX(row), cancel);
    gtk_box_append(GTK_BOX(row), ok);
    gtk_box_append(GTK_BOX(box), words);
    gtk_box_append(GTK_BOX(box), script->field);
    gtk_box_append(GTK_BOX(box), row);
    gtk_window_set_child(GTK_WINDOW(window), box);
    gtk_window_set_default_widget(GTK_WINDOW(window), ok);
    gtk_window_present(GTK_WINDOW(window));
    return;
  }
  bool leaving = kind >= 3;
  GtkAlertDialog *dialog = gtk_alert_dialog_new(
      "%s", leaving ? (kind == 4 ? "Reload this page?" : "Leave this page?") : title.c_str());
  gtk_alert_dialog_set_detail(dialog,
                              leaving ? "Changes you made may not be saved." : message.c_str());
  const char *one[] = {"OK", nullptr};
  const char *two[] = {"Cancel", leaving ? (kind == 4 ? "Reload" : "Leave") : "OK", nullptr};
  gtk_alert_dialog_set_buttons(dialog, kind == 0 ? one : two);
  gtk_alert_dialog_set_cancel_button(dialog, kind == 0 ? -1 : 0);
  gtk_alert_dialog_set_default_button(dialog, kind == 0 ? 0 : 1);
  gtk_alert_dialog_set_modal(dialog, TRUE);
  g_object_set_data(G_OBJECT(dialog), "moonship-kind", GINT_TO_POINTER(kind));
  gtk_alert_dialog_choose(
      dialog, browserWindow(), script->cancel,
      [](GObject *source, GAsyncResult *result, gpointer data) {
        Script *script = (Script *)data;
        GError *error = nullptr;
        int chosen = gtk_alert_dialog_choose_finish(GTK_ALERT_DIALOG(source), result, &error);
        int kind = GPOINTER_TO_INT(g_object_get_data(source, "moonship-kind"));
        bool ok = !error && (kind == 0 || chosen == 1);
        g_clear_error(&error);
        answerScript(script, ok, nullptr);
      },
      script);
  g_object_unref(dialog);
}
void closeScriptDialog(const P &page) {
  auto found = scripts.find(page->number);
  if (found == scripts.end())
    return;
  Script *script = found->second;
  GCancellable *cancel = (GCancellable *)g_object_ref(script->cancel);
  if (script->window)
    answerScript(script, false, nullptr);
  else
    g_cancellable_cancel(cancel);
  g_object_unref(cancel);
}

void showFileDialog(const P &, int mode, const std::string &title, const std::string &path,
                    cef_file_dialog_callback_t *callback) {
  GtkFileDialog *dialog = gtk_file_dialog_new();
  if (!title.empty())
    gtk_file_dialog_set_title(dialog, title.c_str());
  gtk_file_dialog_set_modal(dialog, TRUE);
  if (!path.empty()) {
    char *name = g_path_get_basename(path.c_str());
    if (mode == FILE_DIALOG_SAVE)
      gtk_file_dialog_set_initial_name(dialog, name);
    g_free(name);
  }
  retainCEF(callback);
  g_object_set_data(G_OBJECT(dialog), "moonship-mode", GINT_TO_POINTER(mode));
  GAsyncReadyCallback done = [](GObject *source, GAsyncResult *result, gpointer data) {
    auto *callback = (cef_file_dialog_callback_t *)data;
    GtkFileDialog *dialog = GTK_FILE_DIALOG(source);
    int mode = GPOINTER_TO_INT(g_object_get_data(source, "moonship-mode"));
    std::vector<std::string> paths;
    auto add = [&paths](GFile *file) {
      char *path = file ? g_file_get_path(file) : nullptr;
      if (path)
        paths.push_back(path);
      g_free(path);
    };
    if (mode == FILE_DIALOG_OPEN_MULTIPLE) {
      GListModel *files = gtk_file_dialog_open_multiple_finish(dialog, result, nullptr);
      for (guint i = 0; files && i < g_list_model_get_n_items(files); i++) {
        GFile *file = G_FILE(g_list_model_get_item(files, i));
        add(file);
        g_object_unref(file);
      }
      g_clear_object(&files);
    } else {
      GFile *file = mode == FILE_DIALOG_SAVE ? gtk_file_dialog_save_finish(dialog, result, nullptr)
                    : mode == FILE_DIALOG_OPEN_FOLDER
                        ? gtk_file_dialog_select_folder_finish(dialog, result, nullptr)
                        : gtk_file_dialog_open_finish(dialog, result, nullptr);
      add(file);
      g_clear_object(&file);
    }
    if (paths.empty() || browserQuitting)
      callback->cancel(callback);
    else {
      cef_string_list_t list = stringList(paths);
      callback->cont(callback, list);
      freeStringList(list);
    }
    releaseCEF(callback);
    assistPump();
  };
  if (mode == FILE_DIALOG_OPEN_MULTIPLE)
    gtk_file_dialog_open_multiple(dialog, browserWindow(), nullptr, done, callback);
  else if (mode == FILE_DIALOG_SAVE)
    gtk_file_dialog_save(dialog, browserWindow(), nullptr, done, callback);
  else if (mode == FILE_DIALOG_OPEN_FOLDER)
    gtk_file_dialog_select_folder(dialog, browserWindow(), nullptr, done, callback);
  else
    gtk_file_dialog_open(dialog, browserWindow(), nullptr, done, callback);
  g_object_unref(dialog);
}

// ---- The hidden test window ---------------------------------------------

// --control only. The window is never mapped, so GTK delivers no events.
// Each hook enters at the same function a real event reaches.
bool testClick(const P &page, const std::string &identifier) {
  Pane *pane = paneOf(page);
  if (!pane || !browserTesting())
    return false;
  auto starts = [&identifier](const char *prefix) {
    return identifier.compare(0, strlen(prefix), prefix) == 0;
  };
  if (starts("key-")) {
    // A physical key can have opposite meanings across keyboard layouts.
    struct Key {
      const char *name;
      guint keyval, keycode;
      unsigned state;
    };
    static const Key keys[] = {
        {"key-tr-minus", GDK_KEY_minus, 21, GDK_CONTROL_MASK},
        {"key-tr-plus", GDK_KEY_plus, 13, GDK_CONTROL_MASK | GDK_SHIFT_MASK},
        {"key-tr-equal", GDK_KEY_equal, 19, GDK_CONTROL_MASK | GDK_SHIFT_MASK},
        {"key-us-equal", GDK_KEY_equal, 21, GDK_CONTROL_MASK},
        {"key-us-minus", GDK_KEY_minus, 20, GDK_CONTROL_MASK},
        {"key-reset", GDK_KEY_0, 19, GDK_CONTROL_MASK}};
    for (auto &key : keys)
      if (identifier == key.name)
        return shortcut(pane, key.keyval, key.keycode, (GdkModifierType)key.state, true);
    // key-ctrl+shift+t: any chord by GDK's name for the key.
    unsigned state = 0;
    std::string rest = identifier.substr(4);
    for (;;) {
      if (rest.compare(0, 5, "ctrl+") == 0) {
        state |= GDK_CONTROL_MASK;
        rest = rest.substr(5);
      } else if (rest.compare(0, 6, "shift+") == 0) {
        state |= GDK_SHIFT_MASK;
        rest = rest.substr(6);
      } else if (rest.compare(0, 4, "alt+") == 0) {
        state |= GDK_ALT_MASK;
        rest = rest.substr(4);
      } else
        break;
    }
    guint keyval = gdk_keyval_from_name(rest.c_str());
    if (!keyval || keyval == GDK_KEY_VoidSymbol)
      return false;
    if (shortcut(pane, keyval, 0, (GdkModifierType)state, true))
      return true;
    unsigned extra = 0;
    int code = virtualKey(keyval, 0, extra);
    gunichar typed = keyval == GDK_KEY_Return ? '\r' : gdk_keyval_to_unicode(keyval);
    bool chord = state & (GDK_CONTROL_MASK | GDK_ALT_MASK);
    char16_t unit = typed && typed < 0x10000 && (typed == '\r' || !g_unichar_iscntrl(typed))
                        ? (char16_t)typed
                        : 0;
    unsigned modifiers = flags((GdkModifierType)state) | extra;
    page->host->set_focus(page->host, 1);
    sendKey(page, KEYEVENT_RAWKEYDOWN, code, 0, modifiers, chord ? 0 : unit, unit);
    if (unit && !chord)
      sendKey(page, KEYEVENT_CHAR, unit, 0, modifiers, unit, unit);
    sendKey(page, KEYEVENT_KEYUP, code, 0, modifiers, 0, 0);
    assistPump();
    return true;
  }
  if (starts("type-")) {
    // What an input method commits, one character at a time.
    page->host->set_focus(page->host, 1);
    std::string typed = identifier.substr(5);
    for (const char *p = typed.c_str(); *p; p = g_utf8_next_char(p))
      typeText(pane, std::string(p, g_utf8_next_char(p) - p), 0, 0, 0);
    assistPump();
    return true;
  }
  if (identifier == "location")
    return page->focusLocation();
  if (starts("location-")) {
    // What Return in the address row does with this text.
    gtk_editable_set_text(GTK_EDITABLE(pane->entry), identifier.substr(9).c_str());
    entryActivated(GTK_ENTRY(pane->entry), pane);
    return true;
  }
  if (starts("find-")) {
    enterFind(pane);
    gtk_editable_set_text(GTK_EDITABLE(pane->entry), identifier.substr(5).c_str());
    return true;
  }
  if (starts("content-") || starts("right-") || starts("wheel-")) {
    gchar **parts = g_strsplit(identifier.c_str(), "-", -1);
    bool ok = g_strv_length(parts) == 3;
    if (ok) {
      double x = atof(parts[1]), y = atof(parts[2]);
      if (starts("wheel-")) {
        wheel(pane, -x, -y, (GdkModifierType)0);
      } else {
        guint button = starts("right-") ? 3 : 1;
        webPress(pane, button, 1, x, y, (GdkModifierType)0);
        webRelease(pane, button, 1, x, y, (GdkModifierType)0);
      }
      assistPump();
    }
    g_strfreev(parts);
    return ok;
  }
  if (starts("review-"))
    return captureTest(page, identifier.substr(7));
  if (starts("menu-")) {
    std::string action = identifier.substr(5);
    static const char *allowed[] = {"phone", "tablet", "fit", "detach", "terminal", "left",
                                    "right", "above", "below", "reset", "save-tabs",
                                    "restore-tabs", "forget-tabs", "reopen", "unshare", "copy",
                                    "tools", "pick", "review", "record", "annotate",
                                    "manage-extensions", "visit-store", "close-admin"};
    bool known = false;
    for (const char *name : allowed)
      known |= action == name;
    if (!known)
      return false;
    for (auto &item : browserMenu(page))
      if (item.action == action) {
        item.run();
        return true;
      }
    return false;
  }
  for (auto &b : pane->buttons)
    if (b.id == identifier) {
      if (!b.enabled)
        return false;
      Button copy = b;
      pressButton(pane, copy);
      return true;
    }
  return false;
}
