// The stand-in for the system's zone, put in while other threads allocate
// and free, and asked for once more, as when a page is opened after
// Chromium's framework could not be loaded: memory stays in order.
// Built and run by the test `memory_stays_in_order_as_chromium_is_loaded`.
#import <Foundation/Foundation.h>
#include "../Zone.h"
#include <pthread.h>
#include <stdio.h>

static int failures;
#define CHECK(c)                                                                                   \
  do {                                                                                             \
    if (!(c)) {                                                                                    \
      fprintf(stderr, "zone.m:%d: %s\n", __LINE__, #c);                                           \
      failures++;                                                                                  \
    }                                                                                              \
  } while (0)

static atomic_bool done;
static void *work(void *unused) {
  char *volatile blocks[64] = {0};
  for (unsigned n = 0; !atomic_load(&done); n++) {
    free(blocks[n % 64]);
    blocks[n % 64] = malloc(16 + n * 7 % 1024);
  }
  for (unsigned n = 0; n < 64; n++)
    free(blocks[n]);
  return NULL;
}

// How often a zone is in malloc's list, and whether it is the first.
static unsigned listed(malloc_zone_t *zone, BOOL *first) {
  vm_address_t *zones = NULL;
  unsigned count = 0, times = 0;
  malloc_get_all_zones(mach_task_self(), NULL, &zones, &count);
  for (unsigned i = 0; i < count; i++)
    times += zones[i] == (vm_address_t)zone;
  *first = count && zones[0] == (vm_address_t)zone;
  return times;
}

int main(void) {
  // A stand-in that hands on to itself never comes back.
  alarm(30);
  pthread_t threads[6];
  for (unsigned i = 0; i < 6; i++)
    pthread_create(&threads[i], NULL, work, NULL);
  char *before = malloc(100);
  for (unsigned times = 0; times < 2; times++) {
    standInForSystemZone();
    vm_address_t *zones = NULL;
    unsigned count = 0;
    BOOL first = NO;
    CHECK(malloc_get_all_zones(mach_task_self(), NULL, &zones, &count) == KERN_SUCCESS && count);
    // Chromium looks for this name, and here.
    malloc_zone_t *stand = (malloc_zone_t *)zones[0];
    CHECK(!strcmp(stand->zone_name, "DelegatingDefaultZoneForPartitionAlloc"));
    CHECK(listed(stand, &first) == 1 && first);
    CHECK(systemZone != stand && listed(systemZone, &first) == 1 && !first);
    // A block has a zone, whenever it was allocated, and never this one.
    char *block = malloc(100);
    malloc_zone_t *its = malloc_zone_from_ptr(block), *was = malloc_zone_from_ptr(before);
    CHECK(its && its != stand && was && was != stand);
    CHECK((block = realloc(block, 100000)));
    free(block);
    int *zeros = calloc(1000, sizeof *zeros);
    CHECK(zeros && !zeros[999]);
    free(zeros);
    void *aligned = NULL;
    CHECK(!posix_memalign(&aligned, 4096, 5000) && !((uintptr_t)aligned % 4096));
    free(aligned);
    CHECK(malloc_zone_check(NULL));
  }
  atomic_store(&done, true);
  for (unsigned i = 0; i < 6; i++)
    pthread_join(threads[i], NULL);
  free(before);
  return failures ? 1 : 0;
}
