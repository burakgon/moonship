// Shared by the AppKit and GTK screenshot editors. Coordinates describe
// the exported image in pixels, measured from the top left.
#pragma once
#include <math.h>

typedef enum { MarkBox, MarkArrow, MarkPen, MarkPin, MarkCover, MarkCount } DrawingTool;

static const char *const markNames[] = {"box", "arrow", "pen", "pin", "cover"};
static const char *const markLabels[] = {"Box", "Arrow", "Pen", "Pin", "Cover"};
static const char *const markHints[] = {"Drag a box or click to pin",
                                        "Drag an arrow or click to pin", "Drag to draw freely",
                                        "Click to place a pin", "Drag to hide image pixels"};

typedef struct {
  double x, y, width, height;
} CoveredArea;

// Expand to whole source pixels before scaling for display. A tap or a
// straight line must still leave a visible, fully opaque mark at the edge.
static inline void coverSpan(double start, double end, double limit, double minimum,
                             double *position, double *length) {
  double lower = floor(fmin(start, end)), upper = ceil(fmax(start, end));
  *length = fmax(fmin(minimum, limit), upper - lower);
  *position = fmax(0, fmin(floor((lower + upper - *length) / 2), limit - *length));
}

static inline CoveredArea coveredArea(double ax, double ay, double bx, double by, double width,
                                      double height) {
  double minimum = fmax(4, round(fmin(width, height) * 0.025));
  CoveredArea area;
  coverSpan(ax, bx, width, minimum, &area.x, &area.width);
  coverSpan(ay, by, height, minimum, &area.y, &area.height);
  return area;
}
