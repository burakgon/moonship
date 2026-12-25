#ifndef MOONSHIP_VT_H
#define MOONSHIP_VT_H
#include <stdint.h>
#include <stddef.h>

// A viewer owns one vt::Screen. Use on one executor. Every span, run and
// image is borrowed until the next call on that viewer. Copy before yielding.
typedef struct MSViewer MSViewer;
typedef struct { const uint8_t *data; size_t count; } MSBytes;

// Colors are 0 (default), 0x010000ii (indexed) or 0x02rrggbb (RGB).
typedef struct {
    uint32_t offset, length, fg, bg, underlineColor;
    uint16_t row, col, columns;
    uint8_t attrs, underline;
} MSRun;
typedef struct {
    MSBytes bytes;
    uint64_t serial;
    uint32_t width, height, format;
    int32_t row, col, z;
    uint32_t columns, rows, x, y, w, h, offsetX, offsetY, fitX, fitY;
    // Where a program's placeholders show a part of the image on these cells:
    // the box of columns and rows the whole of it is fit in, and which of them
    // the first cell is. 0 for one put in a place of its own.
    uint32_t boxX, boxY, atX, atY;
} MSImage;
typedef struct {
    MSBytes text;
    const MSRun *runs;
    size_t runCount;
    const MSImage *images;
    size_t imageCount;
    uint64_t first;
    uint16_t columns, rows, column, row;
    uint8_t cursor, reverse, mouse, alternate, synchronizedOutput, bracketedPaste;
} MSFrame;

// Independent of a viewer. Returns 1 for a top-to-bottom, one-byte-per-pixel coverage mask.
uint8_t ms_sprite(uint32_t code, uint16_t width, uint16_t height, uint16_t thickness, uint8_t *output, size_t capacity);
MSViewer *ms_new(uint16_t columns, uint16_t rows);
void ms_free(MSViewer *);
void ms_number(MSViewer *, uint64_t first);
void ms_feed(MSViewer *, MSBytes input);
void ms_resize(MSViewer *, uint16_t columns, uint16_t rows);
MSFrame ms_frame(MSViewer *);
MSBytes ms_key(MSViewer *, uint16_t code, uint8_t modifiers, uint8_t action, MSBytes text);
MSBytes ms_mouse(MSViewer *, uint8_t event, uint16_t column, uint16_t row, uint32_t x, uint32_t y, uint8_t modifiers);
MSBytes ms_paste(MSViewer *, MSBytes text);
// Optional neighboring pages must each be distinct from the tapped viewer.
MSBytes ms_link(MSViewer *, uint16_t row, uint16_t col, const MSViewer *older, const MSViewer *newer);
MSBytes ms_screen_text(MSViewer *);
MSBytes ms_transcript(MSViewer *);
MSBytes ms_copy(MSViewer *, uint16_t row, uint16_t col, uint16_t endRow, uint16_t endCol);
MSBytes ms_replies(MSViewer *);
MSBytes ms_clipboard(MSViewer *);
uint8_t ms_sync(MSViewer *);
uint8_t ms_alt(MSViewer *);
uint8_t ms_tracks_mouse(MSViewer *);
uint64_t ms_first(MSViewer *);
uint64_t ms_start(MSViewer *);
// Exclusive of from. UINT64_MAX when no prompt was observed in that direction.
uint64_t ms_prompt(MSViewer *, uint64_t from, uint8_t forward);
// The source and destination must be distinct viewers of the same stream.
void ms_restore_prompts(MSViewer *, const MSViewer *previous);
void ms_clear_prompts(MSViewer *);
void ms_keep_history(MSViewer *);
void ms_recent_history(MSViewer *);
void ms_clear_history(MSViewer *);
// For a local SSH or Mosh terminal. A finder is independent of input
// buffers and other finders. Advance it only against the original viewer.
typedef struct MSFinder MSFinder;
typedef struct {
    uint64_t firstRow, lastRow;
    uint32_t firstColumn, lastColumn, index, total;
    uint8_t done, found;
} MSMatch;
typedef struct {
    uint64_t row, start;
    uint32_t col;
} MSMoved;
MSFinder *ms_find_start(MSViewer *, MSBytes query, uint64_t row, uint32_t col, uint8_t backwards, uint8_t copying);
MSMatch ms_find_step(MSViewer *, MSFinder *);
void ms_find_free(MSFinder *);
MSMoved ms_motion(MSViewer *, uint64_t row, uint32_t col, uint32_t tag, uint32_t times, MSBytes text);
MSBytes ms_copy_text(MSViewer *, uint64_t row, uint32_t col, uint64_t endRow, uint32_t endCol, uint32_t shape);
MSBytes ms_viewport(MSViewer *, uint64_t top);

// Not this engine's but of draw/phone, a library beside it: diagrams and
// formulas as shapes and words. One asking in JSON, one answer in JSON, NULL
// where there is none. It may be called on any thread, and takes its time.
char *moonship_draw(const uint8_t *asked, size_t length);
void moonship_draw_free(char *said);
#endif
