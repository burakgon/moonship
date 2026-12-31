// One pane per Terminal sits in the App's GtkOverlay, above the OpenGL
// area. Its tab strip and address row are drawn here. The page below them
// is the texture Chromium painted. Every event comes from GTK, so the pane
// works the same on Wayland and X11.
#include "page.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <map>
#include <set>

#include "include/capi/cef_context_menu_handler_capi.h"
#include "include/capi/cef_dialog_handler_capi.h"
#include "include/capi/cef_jsdialog_handler_capi.h"

// ---- A widget with no layout or drawing of its own ----------------------

namespace {
struct Hooks {
  std::function<void(int, int)> allocate;
  std::function<void(GtkSnapshot *, int, int)> draw;
  // What is left out of it and of all in it.
  std::function<std::vector<Cut>()> cuts;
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
  std::vector<Cut> cuts;
  if (hooks && hooks->cuts)
    cuts = hooks->cuts();
  if (!cuts.empty()) {
    // The mask first, which holds what is not drawn, then the rest.
    gtk_snapshot_push_mask(snapshot, GSK_MASK_MODE_INVERTED_ALPHA);
    for (auto &cut : cuts) {
      GdkRGBA black = {0, 0, 0, 1};
      graphene_rect_t at = GRAPHENE_RECT_INIT((float)cut.x, (float)cut.y, (float)cut.width, (float)cut.height);
      GskRoundedRect round;
      gsk_rounded_rect_init_from_rect(&round, &at, (float)MIN(cut.round, MIN(cut.width, cut.height) / 2));
      gtk_snapshot_push_rounded_clip(snapshot, &round);
      gtk_snapshot_append_color(snapshot, &black, &at);
      gtk_snapshot_pop(snapshot);
    }
    gtk_snapshot_pop(snapshot);
  }
  if (hooks && hooks->draw)
    hooks->draw(snapshot, gtk_widget_get_width(widget), gtk_widget_get_height(widget));
  for (GtkWidget *child = gtk_widget_get_first_child(widget); child;
       child = gtk_widget_get_next_sibling(child))
    if (!GTK_IS_NATIVE(child))
      gtk_widget_snapshot_child(widget, child, snapshot);
  if (!cuts.empty())
    gtk_snapshot_pop(snapshot);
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
  std::string id, label, icon;
  double x = 0, y = 0, w = 0, h = 28;
  bool enabled = true;
};

// A page a window shows: its address row and the page under it, over the
// window's view.
struct Pane {
  unsigned number = 0;
  GtkWidget *overlay = nullptr;
  GtkWidget *root = nullptr, *chrome = nullptr, *entry = nullptr, *web = nullptr;
  GtkIMContext *im = nullptr;
  P page;
  GdkRectangle frame = {0, 0, 0, 0};
  std::vector<Button> buttons;
  std::string hot, pressed;
  // Input
  bool filtering = false, composing = false, edited = false, finding = false, syncing = false;
  std::string committed;
  // The keys a site has before the window, by the keyboard's own number: the
  // command, what was held with it, when it came last, whether it is let go, and
  // whether the window still has it to come.
  struct Shared {
    unsigned command = 0, held = 0;
    gint64 at = 0;
    bool gone = false, owed = false;
  };
  std::map<guint, Shared> shared;
  unsigned held = 0;
  int clicks = 0;
  double pointerX = 0, pointerY = 0, restX = 0, restY = 0, speedX = 0, speedY = 0;
  guint fling = 0;
  gint64 flingTime = 0;
};
std::map<unsigned, Pane *> panes;
double stripColor[3] = {0.11, 0.11, 0.12};
GtkWidget *dragging;
// What each window drew over its pages, and those with a menu open.
std::map<GtkWidget *, std::vector<Cut>> drawnOver;
std::set<GtkWidget *> menus;
// Whether a pane is drawn and pressed as it is while nothing is dragged.
void settlePane(Pane *pane) {
  bool dragged = dragging == pane->overlay;
  gtk_widget_set_opacity(pane->root, dragged ? 0.15 : 1);
  gtk_widget_set_can_target(pane->root, !dragged && !menus.count(pane->overlay));
}
std::vector<Cut> cutsIn(const Pane *pane) {
  std::vector<Cut> cuts;
  auto over = drawnOver.find(pane->overlay);
  if (over == drawnOver.end())
    return cuts;
  for (Cut cut : over->second) {
    cut.x -= pane->frame.x;
    cut.y -= pane->frame.y;
    if (cut.x < pane->frame.width && cut.y < pane->frame.height && cut.x + cut.width > 0 && cut.y + cut.height > 0)
      cuts.push_back(cut);
  }
  return cuts;
}
// Whether what the window drew over a pane is at a point of it: the pointer
// is the window's there.
bool cutAt(const Pane *pane, double x, double y) {
  for (auto &cut : cutsIn(pane))
    if (x >= cut.x && y >= cut.y && x < cut.x + cut.width && y < cut.y + cut.height)
      return true;
  return false;
}
GtkCssProvider *style;

Pane *paneFor(unsigned number) {
  auto found = panes.find(number);
  return found == panes.end() ? nullptr : found->second;
}
Pane *paneOf(const P &page) {
  Pane *pane = page ? paneFor((unsigned)page->number) : nullptr;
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

// The address row Chrome draws in its own windows: back, forward, reload,
// the address and Chromium's own menu.
static void layoutToolbar(Pane *pane) {
  P self = pane->page;
  if (!self)
    return;
  std::vector<Button> out;
  double row = (kToolbar - 28) / 2.0;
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
  nav("menu", "Extensions", "more", MAX(100.0, pane->frame.width - 34.0), true);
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
  cairo_rectangle(cr, 0, 0, width, height);
  cairo_fill(cr);
  for (auto &b : pane->buttons) {
    bool down = pane->pressed == b.id, hot = pane->hot == b.id && b.enabled;
    if (down || hot) {
      tinted(cr, 0, down ? 0.24 : 0.17);
      rounded(cr, b.x + 1, b.y + 1, b.w - 2, b.h - 2, 7);
      cairo_fill(cr);
    }
    tinted(cr, 0, b.enabled ? 0.62 : 0.28);
    drawIcon(cr, b.icon, b.x + (b.w - 16) / 2, b.y + (b.h - 16) / 2, 16);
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
  item("Manage Extensions…", "manage-extensions");
  item("Visit Chrome Web Store…", "visit-store");
  if (browserTesting())
    item("Close Extensions", "close-admin");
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

static GtkPopover *menuOf(GtkWidget *widget, const std::vector<MenuItem> &items,
                          std::function<void(bool)> closed) {
  if (browserTesting() || !widget || !gtk_widget_get_mapped(widget) || items.empty()) {
    if (closed)
      closed(false);
    return nullptr;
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
    std::string label = item.line.empty() ? item.label : item.label + "\n" + item.line;
    GMenuItem *row = g_menu_item_new(label.c_str(), ("m." + name).c_str());
    if (!item.key.empty())
      g_menu_item_set_attribute(row, "accel", "s", item.key.c_str());
    g_menu_append_item(section, row);
    g_object_unref(row);
  }
  g_menu_append_section(menu, nullptr, G_MENU_MODEL(section));
  g_object_unref(section);
  GtkWidget *popover = gtk_popover_menu_new_from_model(G_MENU_MODEL(menu));
  g_object_unref(menu);
  gtk_widget_insert_action_group(popover, "m", G_ACTION_GROUP(actions));
  g_object_unref(actions);
  gtk_widget_set_parent(popover, widget);
  gtk_popover_set_has_arrow(GTK_POPOVER(popover), FALSE);
  g_signal_connect(popover, "closed", G_CALLBACK(menuClosed), run);
  return GTK_POPOVER(popover);
}
void popupMenu(GtkWidget *widget, double x, double y, const std::vector<MenuItem> &items,
               std::function<void(bool)> closed) {
  GtkPopover *popover = menuOf(widget, items, std::move(closed));
  if (!popover)
    return;
  GdkRectangle at = {(int)x, (int)y, 1, 1};
  gtk_popover_set_pointing_to(popover, &at);
  // Its page may go while it is open, as to another window.
  g_signal_connect_object(widget, "unmap", G_CALLBACK(gtk_popover_popdown), popover,
                          G_CONNECT_SWAPPED);
  gtk_popover_set_position(popover, GTK_POS_BOTTOM);
  gtk_widget_set_halign(GTK_WIDGET(popover), GTK_ALIGN_START);
  gtk_popover_popup(popover);
}
void popupOver(GtkWidget *button, const std::vector<MenuItem> &items) {
  g_object_ref(button);
  GtkPopover *popover = menuOf(button, items, [button](bool) {
    gtk_widget_unset_state_flags(button, GTK_STATE_FLAG_CHECKED);
    g_object_unref(button);
  });
  if (!popover)
    return;
  gtk_widget_set_state_flags(button, GTK_STATE_FLAG_CHECKED, FALSE);
  // Its window may go while it is open, as when an agent closes the page.
  g_signal_connect_object(button, "unmap", G_CALLBACK(gtk_popover_popdown), popover,
                          G_CONNECT_SWAPPED);
  gtk_popover_set_position(popover, GTK_POS_TOP);
  gtk_widget_set_halign(GTK_WIDGET(popover), GTK_ALIGN_END);
  gtk_popover_popup(popover);
}

static void pressButton(Pane *pane, const Button &pressed) {
  P page = pane->page;
  if (!page || !pressed.enabled)
    return;
  Button b = pressed;
  if (b.id == "menu")
    popupMenu(pane->chrome, b.x, b.y + b.h + 3, browserMenu(page));
  else
    page->perform(b.id);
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
const unsigned kChordFlags = FlagShift | FlagControl | FlagAlt | FlagCommand;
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

// What a US keyboard types with the key of this code. Chromium tells pages a
// key by that name, whatever character is sent beside the code: that one is
// only what gets typed.
char16_t usKey(int code, unsigned modifiers) {
  bool shift = modifiers & FlagShift;
  if (code >= 'A' && code <= 'Z')
    return shift ? code : code - 'A' + 'a';
  if (code >= '0' && code <= '9')
    return shift ? ")!@#$%^&*("[code - '0'] : code;
  if (code >= 96 && code <= 105)
    return '0' + (code - 96);
  switch (code) {
    case 13: return '\r';
    case 32: return ' ';
    case 106: return '*';
    case 107: return '+';
    case 109: return '-';
    case 110: return '.';
    case 111: return '/';
    case 186: return shift ? ':' : ';';
    case 187: return shift ? '+' : '=';
    case 188: return shift ? '<' : ',';
    case 189: return shift ? '_' : '-';
    case 190: return shift ? '>' : '.';
    case 191: return shift ? '?' : '/';
    case 192: return shift ? '~' : '`';
    case 219: return shift ? '{' : '[';
    case 220: return shift ? '|' : '\\';
    case 221: return shift ? '}' : ']';
    case 222: return shift ? '"' : '\'';
    default: return 0;
  }
}
// Where a key of the letters and signs is, as pages are told it.
std::string keyPlace(guint keycode) {
  int code = physical(keycode);
  if (code >= 'A' && code <= 'Z')
    return std::string("Key") + char(code);
  if (code >= '0' && code <= '9')
    return std::string("Digit") + char(code);
  switch (code) {
    case 186: return "Semicolon";
    case 187: return "Equal";
    case 188: return "Comma";
    case 189: return "Minus";
    case 190: return "Period";
    case 191: return "Slash";
    case 192: return "Backquote";
    case 219: return "BracketLeft";
    case 220: return "Backslash";
    case 221: return "BracketRight";
    case 222: return "Quote";
    case 226: return "IntlBackslash";
    default: return keycode == 91 ? "NumpadDecimal" : "";
  }
}
// A key that types a character goes down, or up again. One a US keyboard does
// not have there, as ğ or the € of AltGr, is told by its own name, which a
// field may let letters in by.
void typeKey(const P &page, bool down, int code, guint keycode, unsigned modifiers, char16_t unit) {
  if (unit == usKey(code, modifiers)) {
    if (!down)
      return sendKey(page, KEYEVENT_KEYUP, code, keycode, modifiers, 0, 0);
    sendKey(page, KEYEVENT_RAWKEYDOWN, code, keycode, modifiers, unit, unit);
    return sendKey(page, KEYEVENT_CHAR, code, keycode, modifiers, unit, unit);
  }
  gunichar2 units[] = {unit, 0};
  char *text = g_utf16_to_utf8(units, 1, nullptr, nullptr, nullptr);
  if (!text)
    return;
  Json key = Json::object();
  key.set("type", down ? "keyDown" : "keyUp");
  key.set("key", text);
  key.set("code", keyPlace(keycode));
  key.set("windowsVirtualKeyCode", code);
  key.set("modifiers", modifiers & FlagShift ? 8 : 0);
  key.set("isKeypad", (modifiers & FlagKeypad) != 0);
  if (down)
    key.set("text", text);
  g_free(text);
  page->inspection("Input.dispatchKeyEvent", key);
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

// The letter of a key: on a keyboard with others, the one of its place.
static guint letter(guint keyval, guint keycode) {
  guint key = gdk_keyval_to_lower(keyval), place = physical(keycode);
  return key > 127 && place && place < 128 ? g_ascii_tolower(place) : key;
}

// These would otherwise reach the page, or nothing at all. The translated
// symbol comes first: the US equals key types a minus on Turkish Q.
bool shortcut(Pane *pane, guint keyval, guint keycode, GdkModifierType state, bool inWeb) {
  P page = pane->page;
  if (!page || !page->host)
    return false;
  unsigned held = state & (GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  guint key = letter(keyval, keycode);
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
  if (held == control) {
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
      case 'w': tell(page, PageClose); return true;
      case 't': tell(page, PageNew); return true;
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
    switch (key) {
      case 'm': page->perform("annotate"); return true;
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
  if ((held == (control | alt) || held == (control | alt | shift)) && key == 'i') {
    page->inspect();
    return true;
  }
  return false;
}

// The keys of the window's commands: what is held, the key, and the command. The
// window says them as numbers (`for_pages` in shortcuts.rs), and which of them a
// person chose: those are the window's in a page too. One whose command a page
// does by itself as well, as to find something, comes after the page's own.
struct Chord {
  unsigned command;
  bool own, after;
};
static std::map<std::pair<unsigned, guint>, Chord> chords;
// The one these keys are. A key is named by what it types alone, as the window
// names it: with Shift a digit types another character. A letter of another
// script goes by its place, as in the window's menus.
static Chord chordOf(guint keyval, guint keycode, unsigned held, GdkEvent *event) {
  guint alone = keyval;
  if (event && keycode)
    gdk_display_translate_key(gdk_event_get_display(event), keycode, (GdkModifierType)0,
                              (int)gdk_key_event_get_layout(event), &alone, nullptr, nullptr, nullptr);
  // The keypad's Enter is an Enter here, as it is in the Terminal.
  guint key = alone == GDK_KEY_KP_Enter ? GDK_KEY_Return : gdk_keyval_to_lower(alone);
  auto found = chords.find({held, key});
  if (found == chords.end() && gdk_keyval_to_unicode(alone) > 0x24f)
    found = chords.find({held, letter(alone, keycode)});
  return found == chords.end() ? Chord{} : found->second;
}

// The window's own chords, typed in a page: its tabs and panes, Search (O)
// and its commands (P), the browser (B) and all of the window for it (Enter), a
// new tab (T), a new workspace (N) and the next waiting agent (J). Every other
// chord stays the page's, but for those a person chose.
static bool windowChord(guint keyval, guint keycode, unsigned held) {
  unsigned control = GDK_CONTROL_MASK, shift = GDK_SHIFT_MASK, alt = GDK_ALT_MASK;
  guint key = letter(keyval, keycode);
  bool tab = keyval == GDK_KEY_Tab || keyval == GDK_KEY_ISO_Left_Tab;
  bool arrow = keyval == GDK_KEY_Left || keyval == GDK_KEY_Right || keyval == GDK_KEY_Up ||
               keyval == GDK_KEY_Down;
  if (held == control || held == (control | shift))
    if (tab || keyval == GDK_KEY_Page_Up || keyval == GDK_KEY_Page_Down)
      return true;
  if (held == (control | shift))
    return keyval == GDK_KEY_Return || keyval == GDK_KEY_KP_Enter ||
           (key && key < 128 && strchr("opbtnj", int(key)));
  return held == (control | alt) && arrow;
}
// Those that a site has first, and the window where it leaves them alone: the
// browser beside the session (D), or below it with Alt.
static bool sharedChord(guint keyval, guint keycode, unsigned held) {
  unsigned both = GDK_CONTROL_MASK | GDK_SHIFT_MASK;
  return (held == both || held == (both | GDK_ALT_MASK)) && letter(keyval, keycode) == 'd';
}

gboolean rootKey(GtkEventControllerKey *controller, guint keyval, guint keycode,
                 GdkModifierType state, gpointer data) {
  Pane *pane = (Pane *)data;
  GtkWidget *focus = gtk_root_get_focus(gtk_widget_get_root(pane->root));
  bool inWeb = focus == pane->web;
  unsigned held = state & (GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  Chord chord = chordOf(keyval, keycode, held,
                        gtk_event_controller_get_current_event(GTK_EVENT_CONTROLLER(controller)));
  if ((!chord.own || chord.after) && shortcut(pane, keyval, keycode, state, inWeb))
    return TRUE;
  // The window is told the command and never the key: one that it has no use
  // for would be typed in the Terminal behind.
  bool shared = !chord.own && sharedChord(keyval, keycode, held);
  if (!chord.command || !(chord.own || shared || windowChord(keyval, keycode, held)))
    return FALSE;
  if (shared) {
    // Held down it counts once: beside the session, the next would split that.
    auto &key = pane->shared[keycode];
    gint64 now = g_get_monotonic_time();
    bool again = !key.gone && now - key.at < G_USEC_PER_SEC;
    bool site = inWeb && pane->page && pane->page->host;
    key = {chord.command, flags(state) & kChordFlags, now, false, site && (!again || key.owed)};
    if (site || again)
      return !site;
  }
  tellKey(pane->overlay, chord.command, keycode);
  return TRUE;
}
// The window knows which keys are down: one that is held comes again and again,
// and in the Terminal by then where its command led there.
void rootKeyReleased(GtkEventControllerKey *, guint, guint keycode, GdkModifierType, gpointer data) {
  Pane *pane = (Pane *)data;
  auto shared = pane->shared.find(keycode);
  if (shared != pane->shared.end())
    shared->second.gone = true;
  tellKey(pane->overlay, 0, keycode);
}

void typeText(Pane *pane, const std::string &typed, int code, guint keycode, unsigned modifiers) {
  P page = pane->page;
  std::u16string units = wide(typed);
  if (units.size() == 1) {
    typeKey(page, true, code ? code : 229, keycode, modifiers, units[0]);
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
    return TRUE;
  }
  gunichar typed = keyval == GDK_KEY_Return || keyval == GDK_KEY_KP_Enter
                       ? '\r'
                       : gdk_keyval_to_unicode(keyval);
  bool chord = held & (GDK_CONTROL_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  char16_t unit = typed && typed < 0x10000 && !g_unichar_iscntrl(typed) ? (char16_t)typed : 0;
  if (typed == '\r')
    unit = '\r';
  if (unit && !chord)
    typeKey(page, true, code, keycode, modifiers, unit);
  else
    sendKey(page, KEYEVENT_RAWKEYDOWN, code, keycode, modifiers, 0, unit);
  if (browserBridged() && held == GDK_CONTROL_MASK && (key == 'c' || key == 'x'))
    exportSelection(page);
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
  unsigned modifiers = flags(state) | extra | pane->held;
  gunichar typed = gdk_keyval_to_unicode(keyval);
  bool chord = state & (GDK_CONTROL_MASK | GDK_ALT_MASK | GDK_SUPER_MASK);
  if (typed > ' ' && typed < 0x10000 && !g_unichar_iscntrl(typed) && !chord)
    typeKey(page, false, code, keycode, modifiers, (char16_t)typed);
  else
    sendKey(page, KEYEVENT_KEYUP, code, keycode, modifiers, 0, 0);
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
  tell(page, PagePressed);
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
    tell(pane->page, PagePressed);
  }
}

// ---- The address row's pointer ------------------------------------------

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
  // Moonship's blue, as light as the look needs it for white words on it.
  const char *blue = dark() ? "#4f7dff" : "#2f62f0";
  char css[1800];
  g_snprintf(css, sizeof(css),
             "entry.moonship-address{min-height:28px;padding:0 10px;margin:0;border-radius:8px;"
             "border:1px solid rgba(%s,0.14);background:rgba(%s,0.08);background-image:none;"
             "color:rgba(%s,0.92);caret-color:rgba(%s,0.92);box-shadow:none;outline:none;"
             "font-size:13px;}"
             "entry.moonship-address:focus-within{border-color:#4f7dff;"
             "background:rgba(%s,0.04);outline:none;}"
             "entry.moonship-address>text>placeholder{color:rgba(%s,0.5);}"
             "entry.moonship-address>text>selection{background:rgba(79,125,255,0.45);"
             "color:rgba(%s,0.95);}"
             ".moonship-left{border-bottom-left-radius:12px;}"
             ".moonship-right{border-bottom-right-radius:12px;}"
             "button.moonship-main:not(:disabled):not(:backdrop){background-image:none;"
             "background-color:%s;border-color:%s;color:#fff;}"
             "button.moonship-main:hover:not(:disabled){filter:brightness(1.08);}"
             "button.moonship-main:active:not(:disabled){filter:brightness(0.9);}",
             fg, fg, fg, fg, fg, fg, fg, blue, blue);
  gtk_css_provider_load_from_string(style, css);
}

void resizePage(const P &page, int width, int height) {
  double scale = paneScale(browserOverlay(page));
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
  if (shown) {
    resizePage(page, page->width, page->height);
    captureReattach(page);
  }
}

Pane *makePane(unsigned number, GtkWidget *overlay) {
  Pane *pane = new Pane;
  pane->number = number;
  pane->overlay = overlay;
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
                                 "Back, forward, reload and the address", -1);

  // The root is never a target itself.
  root->contains = [](double, double) { return false; };
  root->cuts = [pane] { return cutsIn(pane); };
  root->allocate = [pane](int width, int height) {
    int top = MIN(height, (int)kToolbar);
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
    GtkAllocation field = {100, (kToolbar - tall) / 2, MAX(minimum, width - 142), tall};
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
    return pane->page && x >= 0 && y >= 0 && x < pane->frame.width && y < (double)kToolbar && !cutAt(pane, x, y);
  };
  web->contains = [pane](double x, double y) {
    return x >= 0 && y >= 0 && x < gtk_widget_get_width(pane->web) && y < gtk_widget_get_height(pane->web) &&
           !cutAt(pane, x, y + double(kToolbar));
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
  g_signal_connect(keys, "key-released", G_CALLBACK(rootKeyReleased), pane);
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
  gtk_overlay_add_overlay(GTK_OVERLAY(overlay), pane->root);
  panes[number] = pane;
  return pane;
}
} // namespace

// ---- What browser.cc asks of the view -----------------------------------

void installOverlay(GtkWidget *overlay) {
  g_signal_connect(overlay, "get-child-position", G_CALLBACK(place), nullptr);
  g_signal_connect(overlay, "notify::scale-factor", G_CALLBACK(rescale), nullptr);
  restyle();
}
static GtkWindow *windowOf(GtkWidget *overlay) {
  GtkRoot *root = overlay ? gtk_widget_get_root(overlay) : nullptr;
  return root && GTK_IS_WINDOW(root) ? GTK_WINDOW(root) : nullptr;
}
GtkWindow *browserWindow(const P &page) { return windowOf(browserOverlay(page)); }
double paneScale(GtkWidget *overlay) {
  if (!overlay || browserTesting())
    return 1;
  GtkNative *native = gtk_widget_get_native(overlay);
  GdkSurface *surface = native ? gtk_native_get_surface(native) : nullptr;
  if (surface)
    return gdk_surface_get_scale(surface);
  return MAX(1, gtk_widget_get_scale_factor(overlay));
}
// Paint as often as the display shows. Chromium's default is 30 a second.
int paneRefresh(GtkWidget *overlay) {
  GtkNative *native = overlay ? gtk_widget_get_native(overlay) : nullptr;
  GdkSurface *surface = native ? gtk_native_get_surface(native) : nullptr;
  GdkMonitor *monitor = surface ? gdk_display_get_monitor_at_surface(
                                      gdk_surface_get_display(surface), surface)
                                : nullptr;
  int rate = monitor ? (gdk_monitor_get_refresh_rate(monitor) + 500) / 1000 : 60;
  return CLAMP(rate ? rate : 60, 30, 120);
}
void showPane(const P &page, const GdkRectangle &frame, unsigned corners) {
  Pane *pane = paneFor((unsigned)page->number);
  if (!pane)
    pane = makePane((unsigned)page->number, page->overlay);
  // Round where it meets the card's corners, as the card is.
  const char *round[] = {(corners & 1) ? "moonship-left" : "moonship-page",
                         (corners & 2) ? "moonship-right" : "moonship-page", nullptr};
  gtk_widget_set_css_classes(pane->root, round);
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
  resizePage(page, frame.width, frame.height - kToolbar);
  if (!page->awake && page->host) {
    page->awake = true;
    page->host->was_hidden(page->host, 0);
  }
  if (!page->texture && page->host)
    page->host->invalidate(page->host, PET_VIEW);
  layoutToolbar(pane);
  syncToolbar(page);
  setPageCursor(page);
  setPageTooltip(page);
  settlePane(pane);
  if (!gtk_widget_get_visible(pane->root))
    gtk_widget_set_visible(pane->root, TRUE);
  if (moved) {
    gtk_widget_queue_allocate(pane->root);
    gtk_widget_queue_allocate(pane->overlay);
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
void removePane(unsigned number) {
  Pane *pane = paneFor(number);
  if (!pane)
    return;
  panes.erase(number);
  stopFling(pane);
  if (pane->page)
    pane->page->attached = false;
  gtk_im_context_set_client_widget(pane->im, nullptr);
  g_signal_handlers_disconnect_by_data(pane->im, pane);
  GtkIMContext *im = pane->im;
  GtkWidget *root = pane->root;
  pane->root = pane->chrome = pane->entry = pane->web = nullptr;
  gtk_overlay_remove_overlay(GTK_OVERLAY(pane->overlay), root);
  g_object_unref(im);
  // A handler of this pane may still be on the stack.
  soon([pane] { delete pane; });
}
bool paneAttached(const P &page) { return page && page->attached && paneOf(page); }
bool paneHasFocus(unsigned number) {
  Pane *pane = paneFor(number);
  GtkWindow *window = pane ? windowOf(pane->overlay) : nullptr;
  GtkWidget *focus = window ? gtk_window_get_focus(window) : nullptr;
  return focus && pane->root &&
         (focus == pane->root || gtk_widget_is_ancestor(focus, pane->root));
}
bool terminalFocused(GtkWidget *overlay) {
  GtkWindow *window = windowOf(overlay);
  GtkWidget *focus = window ? gtk_window_get_focus(window) : nullptr;
  return window && focus == gtk_overlay_get_child(GTK_OVERLAY(overlay));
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
  layoutToolbar(pane);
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
// A key that a site was given and left alone: whether it is the window's. It
// may be let go by the time the site is through with it.
bool keyUnused(const P &page, const cef_key_event_t &event) {
  Pane *pane = paneOf(page);
  if (!pane || event.type == KEYEVENT_KEYUP || event.type == KEYEVENT_CHAR)
    return false;
  guint keycode = (guint)event.native_key_code;
  auto found = pane->shared.find(keycode);
  if (found == pane->shared.end() || !found->second.owed ||
      found->second.held != (event.modifiers & kChordFlags))
    return false;
  found->second.owed = false;
  soon([page, keycode] {
    Pane *pane = paneOf(page);
    if (!pane)
      return;
    auto key = pane->shared[keycode];
    GtkWidget *overlay = pane->overlay;
    tellKey(overlay, key.command, keycode);
    if (key.gone)
      tellKey(overlay, 0, keycode);
  });
  return true;
}
void setChords(const std::vector<std::string> &words) {
  chords.clear();
  bool own = false;
  for (auto &word : words) {
    own |= word == "own";
    unsigned held = 0, key = 0;
    int command = 0;
    if (sscanf(word.c_str(), "%u:%u:%d", &held, &key, &command) != 3)
      continue;
    std::pair<unsigned, guint> keys{held, key < 0xff00 ? gdk_unicode_to_keyval(key) : key};
    if (own || !chords.count(keys))
      chords[keys] = {(unsigned)abs(command), own, command < 0};
  }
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
void setPanesDragging(GtkWidget *overlay) {
  dragging = overlay;
  for (auto &entry : panes)
    if (entry.second->root)
      settlePane(entry.second);
}
GtkWidget *panesDragging() { return dragging; }
void setPanesOver(GtkWidget *overlay, bool menu, const std::vector<Cut> &cuts) {
  if (cuts.empty())
    drawnOver.erase(overlay);
  else
    drawnOver[overlay] = cuts;
  if (menu)
    menus.insert(overlay);
  else
    menus.erase(overlay);
  for (auto &entry : panes)
    if (entry.second->root && entry.second->overlay == overlay) {
      settlePane(entry.second);
      gtk_widget_queue_draw(entry.second->root);
    }
}
void forgetOver(GtkWidget *overlay) {
  drawnOver.erase(overlay);
  menus.erase(overlay);
}
std::vector<Cut> cutsOf(const P &page) {
  Pane *pane = paneOf(page);
  return pane ? cutsIn(pane) : std::vector<Cut>();
}
bool menuOver(GtkWidget *overlay) { return menus.count(overlay) != 0; }

// ---- Sheets and menus ---------------------------------------------------

void noticeSheet(GtkWidget *overlay, const std::string &message, const std::string &detail) {
  GtkAlertDialog *dialog = gtk_alert_dialog_new("%s", message.c_str());
  if (!detail.empty())
    gtk_alert_dialog_set_detail(dialog, detail.c_str());
  gtk_alert_dialog_set_modal(dialog, TRUE);
  gtk_alert_dialog_show(dialog, windowOf(overlay));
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
  int page = 0, kind = 0;
  std::string message;
  bool done = false, moving = false;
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
// A question with something to type, over the window its page is in: the words,
// the fields, Cancel, and what Return does. Which was pressed is the button's
// "moonship-ok".
GtkWidget *askInWindow(const P &page, const std::string &title, const std::string &words,
                       const std::vector<GtkWidget *> &fields, const char *does,
                       GCallback pressed, GCallback closed, gpointer data) {
  GtkWidget *window = gtk_window_new();
  gtk_window_set_title(GTK_WINDOW(window), title.c_str());
  gtk_window_set_transient_for(GTK_WINDOW(window), browserWindow(page));
  gtk_window_set_modal(GTK_WINDOW(window), TRUE);
  gtk_window_set_default_size(GTK_WINDOW(window), 420, -1);
  GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
  for (auto side : {gtk_widget_set_margin_top, gtk_widget_set_margin_bottom,
                    gtk_widget_set_margin_start, gtk_widget_set_margin_end})
    side(box, 18);
  GtkWidget *label = gtk_label_new(words.c_str());
  gtk_label_set_wrap(GTK_LABEL(label), TRUE);
  gtk_label_set_xalign(GTK_LABEL(label), 0);
  gtk_box_append(GTK_BOX(box), label);
  for (GtkWidget *field : fields) {
    g_object_set(field, "activates-default", TRUE, nullptr);
    gtk_box_append(GTK_BOX(box), field);
  }
  GtkWidget *row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
  gtk_widget_set_halign(row, GTK_ALIGN_END);
  GtkWidget *cancel = gtk_button_new_with_label("Cancel"), *ok = gtk_button_new_with_label(does);
  g_object_set_data(G_OBJECT(ok), "moonship-ok", ok);
  g_signal_connect(cancel, "clicked", pressed, data);
  g_signal_connect(ok, "clicked", pressed, data);
  g_signal_connect(window, "close-request", closed, data);
  gtk_box_append(GTK_BOX(row), cancel);
  gtk_box_append(GTK_BOX(row), ok);
  gtk_box_append(GTK_BOX(box), row);
  gtk_window_set_child(GTK_WINDOW(window), box);
  gtk_window_set_default_widget(GTK_WINDOW(window), ok);
  gtk_window_present(GTK_WINDOW(window));
  return window;
}
std::string whoAsks(const P &page) {
  std::string host = hostName(page->address);
  return host.empty() ? "This page says" : host + " says";
}
// All but a prompt, in a dialog of GTK's.
void askScript(const P &page, Script *script) {
  int kind = script->kind;
  bool leaving = kind >= 3;
  GtkAlertDialog *dialog = gtk_alert_dialog_new(
      "%s",
      leaving ? (kind == 4 ? "Reload this page?" : "Leave this page?") : whoAsks(page).c_str());
  gtk_alert_dialog_set_detail(
      dialog, leaving ? "Changes you made may not be saved." : script->message.c_str());
  const char *one[] = {"OK", nullptr};
  const char *two[] = {"Cancel", leaving ? (kind == 4 ? "Reload" : "Leave") : "OK", nullptr};
  gtk_alert_dialog_set_buttons(dialog, kind == 0 ? one : two);
  gtk_alert_dialog_set_cancel_button(dialog, kind == 0 ? -1 : 0);
  gtk_alert_dialog_set_default_button(dialog, kind == 0 ? 0 : 1);
  gtk_alert_dialog_set_modal(dialog, TRUE);
  gtk_alert_dialog_choose(
      dialog, browserWindow(page), script->cancel,
      [](GObject *source, GAsyncResult *result, gpointer data) {
        Script *script = (Script *)data;
        GError *error = nullptr;
        int chosen = gtk_alert_dialog_choose_finish(GTK_ALERT_DIALOG(source), result, &error);
        bool ok = !error && (script->kind == 0 || chosen == 1);
        bool moving = error && script->moving;
        g_clear_error(&error);
        script->moving = false;
        for (auto &page : allPages())
          if (moving && page->number == script->page) {
            g_object_unref(script->cancel);
            script->cancel = g_cancellable_new();
            return askScript(page, script);
          }
        answerScript(script, ok, nullptr);
      },
      script);
  g_object_unref(dialog);
}
} // namespace

// alert, confirm, prompt, then leaving and reloading a page with unsaved work.
void showScriptDialog(const P &page, int kind, const std::string &message, const std::string &value,
                      cef_jsdialog_callback_t *callback) {
  closeScriptDialog(page);
  Script *script = new Script{callback, g_cancellable_new()};
  script->page = page->number;
  script->kind = kind;
  script->message = message;
  retainCEF(callback);
  scripts[page->number] = script;
  if (kind == 2) {
    script->field = gtk_entry_new();
    gtk_editable_set_text(GTK_EDITABLE(script->field), value.c_str());
    script->window = askInWindow(page, whoAsks(page), message, {script->field}, "OK",
                                 G_CALLBACK(promptAnswered), G_CALLBACK(promptClosed), script);
    return;
  }
  askScript(page, script);
}
// Its page is in another window now, and asks there: GTK's dialog would go
// with the window it is over, unanswered, and the page wait for ever.
void moveScriptDialog(const P &page) {
  auto found = scripts.find(page->number);
  if (found == scripts.end())
    return;
  Script *script = found->second;
  if (script->window) {
    gtk_window_set_transient_for(GTK_WINDOW(script->window), browserWindow(page));
    return;
  }
  script->moving = true;
  GCancellable *cancel = (GCancellable *)g_object_ref(script->cancel);
  g_cancellable_cancel(cancel);
  g_object_unref(cancel);
}
void closeScriptDialog(const P &page) {
  auto found = scripts.find(page->number);
  if (found == scripts.end())
    return;
  Script *script = found->second;
  script->moving = false;
  GCancellable *cancel = (GCancellable *)g_object_ref(script->cancel);
  if (script->window)
    answerScript(script, false, nullptr);
  else
    g_cancellable_cancel(cancel);
  g_object_unref(cancel);
}

namespace {
// The one window that asks for a page's name and password.
struct Asking {
  int page;
  GtkWidget *window, *name, *password;
};
std::map<int, Asking> asking;
void signInAnswered(int number, bool ok) {
  auto found = asking.find(number);
  if (found == asking.end())
    return;
  Asking asked = found->second;
  asking.erase(found);
  std::string name = gtk_editable_get_text(GTK_EDITABLE(asked.name)),
              password = gtk_editable_get_text(GTK_EDITABLE(asked.password));
  gtk_window_destroy(GTK_WINDOW(asked.window));
  for (auto &page : allPages())
    if (page->number == number)
      return answerSignIn(P(page), ok, name, password);
}
void signInPressed(GtkWidget *button, gpointer data) {
  signInAnswered(GPOINTER_TO_INT(data), g_object_get_data(G_OBJECT(button), "moonship-ok"));
}
gboolean signInClosed(GtkWindow *, gpointer data) {
  signInAnswered(GPOINTER_TO_INT(data), false);
  return TRUE;
}
gboolean signInKey(GtkEventControllerKey *, guint key, guint, GdkModifierType, gpointer data) {
  if (key == GDK_KEY_Escape)
    signInAnswered(GPOINTER_TO_INT(data), false);
  return key == GDK_KEY_Escape;
}
} // namespace

void showSignIn(const P &page) {
  if (page->signIns.empty() || !page->attached || asking.count(page->number))
    return;
  const SignIn &asks = page->signIns.front();
  std::string words = asks.proxy ? "The proxy " + asks.place + " asks for a name and a password."
                                 : asks.place + " asks for a name and a password.";
  if (asks.open)
    words += "\nThe connection to it is not private.";
  GtkWidget *name = gtk_entry_new(), *password = gtk_password_entry_new();
  gtk_entry_set_placeholder_text(GTK_ENTRY(name), "Name");
  g_object_set(password, "placeholder-text", "Password", "show-peek-icon", TRUE, nullptr);
  gpointer number = GINT_TO_POINTER(page->number);
  GtkWidget *window =
      askInWindow(page, "Sign In", words, {name, password}, "Sign In", G_CALLBACK(signInPressed),
                  G_CALLBACK(signInClosed), number);
  GtkEventController *keys = gtk_event_controller_key_new();
  gtk_event_controller_set_propagation_phase(keys, GTK_PHASE_CAPTURE);
  g_signal_connect(keys, "key-pressed", G_CALLBACK(signInKey), number);
  gtk_widget_add_controller(window, keys);
  asking[page->number] = Asking{page->number, window, name, password};
}
void closeSignIn(const P &page) {
  auto found = asking.find(page->number);
  if (found == asking.end())
    return;
  GtkWidget *window = found->second.window;
  asking.erase(found);
  gtk_window_destroy(GTK_WINDOW(window));
}
void moveSignIn(const P &page) {
  auto found = asking.find(page->number);
  if (found != asking.end())
    gtk_window_set_transient_for(GTK_WINDOW(found->second.window), browserWindow(page));
}

void showFileDialog(const P &page, int mode, const std::string &title, const std::string &path,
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
  };
  if (mode == FILE_DIALOG_OPEN_MULTIPLE)
    gtk_file_dialog_open_multiple(dialog, browserWindow(page), nullptr, done, callback);
  else if (mode == FILE_DIALOG_SAVE)
    gtk_file_dialog_save(dialog, browserWindow(page), nullptr, done, callback);
  else if (mode == FILE_DIALOG_OPEN_FOLDER)
    gtk_file_dialog_select_folder(dialog, browserWindow(page), nullptr, done, callback);
  else
    gtk_file_dialog_open(dialog, browserWindow(page), nullptr, done, callback);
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
    if (unit && !chord) {
      typeKey(page, true, code, 0, modifiers, unit);
      typeKey(page, false, code, 0, modifiers, unit);
    } else {
      sendKey(page, KEYEVENT_RAWKEYDOWN, code, 0, modifiers, 0, unit);
      sendKey(page, KEYEVENT_KEYUP, code, 0, modifiers, 0, 0);
    }
    return true;
  }
  if (starts("type-")) {
    // What an input method commits, one character at a time.
    page->host->set_focus(page->host, 1);
    std::string typed = identifier.substr(5);
    for (const char *p = typed.c_str(); *p; p = g_utf8_next_char(p))
      typeText(pane, std::string(p, g_utf8_next_char(p) - p), 0, 0, 0);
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
    }
    g_strfreev(parts);
    return ok;
  }
  if (starts("review-"))
    return captureTest(page, identifier.substr(7));
  if (starts("menu-")) {
    std::string action = identifier.substr(5);
    static const char *allowed[] = {"manage-extensions", "visit-store", "close-admin"};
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
