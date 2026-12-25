// Structures of ours that Chromium calls and counts.
#pragma once
#include "page.h"

#include <atomic>
#include <cstddef>

// CEF passes one reference for each ref-counted argument to a callback.
// Likewise, give it a reference when passing a structure back across the ABI.
struct Ref {
  void *p;
  ~Ref() { releaseCEF(p); }
};

// Each handler is shared across pages, anchored for the lifetime of the App.
template <typename T> struct Handler {
  T value;
  std::atomic<int> count;
};
void countHandler(cef_base_ref_counted_t *base, size_t size);
template <typename T> void init(Handler<T> &h) {
  static_assert(offsetof(Handler<T>, count) == sizeof(T), "the count follows the structure");
  h.count = 1;
  countHandler((cef_base_ref_counted_t *)&h.value, sizeof(T));
}
template <typename T> T *lend(Handler<T> &h) {
  retainCEF(&h.value);
  return &h.value;
}
