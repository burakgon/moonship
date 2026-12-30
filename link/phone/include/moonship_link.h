// What carries Moonship's links, for the apps of the phones (link/phone).
// Every function can be called from any thread.
#ifndef MOONSHIP_LINK_H
#define MOONSHIP_LINK_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

typedef struct moonship_link moonship_link;
typedef struct moonship_link_channel moonship_link_channel;

// A key of 32 bytes, and what others know it by: 64 hexadecimal digits,
// without a zero behind them.
void moonship_link_key(uint8_t *secret);
void moonship_link_id(const uint8_t *secret, uint8_t *id);

// The one endpoint of the app: null where the system gives it none. Closing
// waits a moment, and nothing that belongs to it is used afterwards.
moonship_link *moonship_link_open(const uint8_t *secret);
void moonship_link_close(moonship_link *link);

// The network changed, or the app is in front again.
void moonship_link_changed(const moonship_link *link, bool was_away);

// A computer may be found here as well: {"id": …, "at": […]}. Whatever looks
// for it already hears of it at once.
void moonship_link_learn(const moonship_link *link, const uint8_t *way, size_t count);

// Which computers are connected, as JSON: how long it is, written where there
// is room for all of it.
size_t moonship_link_connected(const moonship_link *link, uint8_t *into, size_t room);

// Opens a stream. `asked` is JSON: {"way": {"id": …, "at": […], "names": […],
// "relay": …}, "channel": 1, "pack": true, "within": 3000, "answers": 5000,
// "quiet": false}; without "pack" how far the computer is says whether it
// packs. An app that is out of sight and only listens asks for a quiet one, by
// which the phone can sleep. Without a stream `why` says refused, silent,
// nowhere or other.
typedef void (*moonship_link_dialled)(void *context, moonship_link_channel *channel, const uint8_t *why, size_t count);
void moonship_link_dial(const moonship_link *link, const uint8_t *asked, size_t asked_count, const uint8_t *opening,
                        size_t opening_count, void *context, moonship_link_dialled done);
// The same, and waits; `why` has room for 16 bytes and ends with a zero.
moonship_link_channel *moonship_link_dial_now(const moonship_link *link, const uint8_t *asked, size_t asked_count,
                                              const uint8_t *opening, size_t opening_count, uint8_t *why);

// Reads at least one byte: none where the other side has ended. One read at
// a time.
typedef void (*moonship_link_received)(void *context, const uint8_t *bytes, size_t count, bool broken);
void moonship_link_receive(const moonship_link_channel *channel, size_t most, void *context,
                           moonship_link_received done);
// The same, and waits: how many, or -1 where it is broken off.
ssize_t moonship_link_read(const moonship_link_channel *channel, uint8_t *into, size_t room);

// Sends all of it, in the order of the calls.
typedef void (*moonship_link_sent)(void *context, bool broken);
void moonship_link_send(const moonship_link_channel *channel, const uint8_t *bytes, size_t count, void *context,
                        moonship_link_sent done);
// The same, and waits: false where it is broken off.
bool moonship_link_write(const moonship_link_channel *channel, const uint8_t *bytes, size_t count);

// Nothing more comes from here; what was sent arrives.
void moonship_link_finish(const moonship_link_channel *channel);
// Over both ways: whatever waits on it says so at once.
void moonship_link_end(const moonship_link_channel *channel);
// Ends it and frees it: nothing uses it afterwards.
void moonship_link_free(moonship_link_channel *channel);

#endif
