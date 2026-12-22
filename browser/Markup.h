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

// What the window's "…" offers besides its two buttons, in its order: what
// takes the share away stands last, alone.
typedef enum { ReviewSave, ReviewCopyImage, ReviewCopyRequest, ReviewRevoke, ReviewChoices } ReviewChoice;
static const char *const choiceNames[] = {"save", "copy-image", "copy-request", "revoke"};
static const char *const choiceLabels[] = {"Save…", "Copy Image", "Copy Request", "Revoke"};
static const char *const choiceHints[] = {
    "", "", "Copy a request for the agent. Nothing is sent to the Terminal.",
    "Stop agents from retrieving this share. Files already saved are unchanged."};
// Why Copy Request waits: agents would be sent to the version before.
static const char *const choiceWaits = "Update the share first";

// Whether a choice is there now: not at all where it has nothing to act on,
// and dim, saying why, where it only waits.
typedef enum { ChoiceAbsent, ChoiceDim, ChoiceReady } ChoiceState;
static inline ChoiceState choiceState(int choice, int video, int shared, int pending) {
  if (choice == ReviewCopyImage)
    return video ? ChoiceAbsent : ChoiceReady;
  if (choice == ReviewCopyRequest)
    return !shared ? ChoiceAbsent : pending ? ChoiceDim : ChoiceReady;
  if (choice == ReviewRevoke)
    return shared ? ChoiceReady : ChoiceAbsent;
  return ChoiceReady;
}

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
