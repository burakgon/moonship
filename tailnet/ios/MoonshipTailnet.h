#ifndef MOONSHIP_TAILNET_H
#define MOONSHIP_TAILNET_H
#include <stdint.h>

// The app as a device of a person's Tailscale network (`tailnet`, ADR-0077).
// Every text that is returned is the caller's, for MSTailnetFree. Known,
// Start, Stop and SignOut are called one after another. What takes a number of
// milliseconds may wait as long, and Stop some seconds: not on the main thread.

// Whose sign-in is kept in `folder`, sealed with 32 bytes of `key`: how it
// stands, as MSTailnetWait tells it. Nothing is started. `control` is empty,
// but for tests.
char *MSTailnetKnown(const char *folder, const uint8_t *key, int32_t length, const char *name, const char *control);
void MSTailnetStart(const char *folder, const uint8_t *key, int32_t length, const char *name, const char *control);
void MSTailnetStop(void);
// Null where the network was told; else why not. It is forgotten here in both.
char *MSTailnetSignOut(int32_t milliseconds);
// How it stands, as JSON, once its `serial` is above `after`.
char *MSTailnetWait(uint64_t after, int32_t milliseconds);
// The app is back in front, or the phone has another way to the internet.
void MSTailnetWoken(void);
int32_t MSTailnetHas(const char *host);
// A port of 127.0.0.1 that leads to `port` of `host` for one connection. 0
// where there is none, with why: "state:" and how the network stands, "none"
// where the network has no such computer, "late", or words of the system.
int32_t MSTailnetOpen(const char *host, int32_t port, int32_t datagrams, int32_t milliseconds, char **why);
void MSTailnetClose(int32_t door);
void MSTailnetFree(char *text);

#endif
