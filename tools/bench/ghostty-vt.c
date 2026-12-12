// Optional counterpart to crates/vt/examples/throughput.rs. No window or PTY.
#include <ghostty/vt.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

int main(int argc, char **argv) {
    if (argc != 6) return 1;
    const uint16_t cols = atoi(argv[1]), rows = atoi(argv[2]);
    const size_t chunk = strtoul(argv[3], NULL, 10);
    const size_t lines = strtoul(argv[4], NULL, 10), bytes = SIZE_MAX;
    const size_t len = strtoul(argv[5], NULL, 10);
    uint8_t *data = malloc(len);
    if (!chunk || !data || fread(data, 1, len, stdin) != len) return 1;

    GhosttyTerminal terminal;
    if (ghostty_terminal_new(NULL, &terminal, cols, rows) != GHOSTTY_SUCCESS ||
        ghostty_terminal_set(terminal, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &bytes) != GHOSTTY_SUCCESS ||
        ghostty_terminal_set(terminal, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES, &lines) != GHOSTTY_SUCCESS)
        return 1;
    const uint8_t graphemes[] = "\x1b[?2027h";
    ghostty_terminal_vt_write(terminal, graphemes, sizeof(graphemes) - 1);
    GhosttyTerminalModeConfig mode = {.mode = GHOSTTY_MODE_GRAPHEME_CLUSTER};
    if (ghostty_terminal_get(terminal, GHOSTTY_TERMINAL_DATA_MODE, &mode) != GHOSTTY_SUCCESS || !mode.value) {
        fprintf(stderr, "Could not enable grapheme clusters\n");
        return 1;
    }
    struct timespec start, end;
    clock_gettime(CLOCK_MONOTONIC, &start);
    for (size_t i = 0; i < len; i += chunk)
        ghostty_terminal_vt_write(terminal, data + i, len - i < chunk ? len - i : chunk);
    clock_gettime(CLOCK_MONOTONIC, &end);
    double elapsed = (end.tv_sec - start.tv_sec) + (end.tv_nsec - start.tv_nsec) * 1e-9;
    size_t history;
    if (ghostty_terminal_get(terminal, GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS, &history) != GHOSTTY_SUCCESS)
        return 1;
    printf("libghostty-vt %.1f MB/s  %zu rows\n", len / 1e6 / elapsed, history);
    ghostty_terminal_free(terminal);
    free(data);
}
