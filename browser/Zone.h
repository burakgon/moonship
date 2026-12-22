// Chromium's allocator makes itself the first of malloc's zones as its
// framework is loaded. For that it takes the system's zone out of the list
// and puts it back behind its own: a block another thread frees in between
// has no zone, and Chromium stops the whole App over it. It leaves the
// system's zone in the list where the first zone is a stand-in with the
// name below, as its own programs have it before they start a thread. The
// App's threads run by then. So this stand-in, which hands everything on to
// the system's zone, also answers for that zone's blocks while it takes the
// first place from it.
#include <mach/mach.h>
#include <malloc/malloc.h>
#include <stdatomic.h>
#include <string.h>

static malloc_zone_t *systemZone;
static atomic_bool answersForSystem;

static size_t standSize(malloc_zone_t *z, const void *p) {
  return atomic_load(&answersForSystem) ? systemZone->size(systemZone, p) : 0;
}
static void *standMalloc(malloc_zone_t *z, size_t size) {
  return systemZone->malloc(systemZone, size);
}
static void *standCalloc(malloc_zone_t *z, size_t count, size_t size) {
  return systemZone->calloc(systemZone, count, size);
}
static void *standValloc(malloc_zone_t *z, size_t size) {
  return systemZone->valloc(systemZone, size);
}
static void *standRealloc(malloc_zone_t *z, void *p, size_t size) {
  return systemZone->realloc(systemZone, p, size);
}
static void *standMemalign(malloc_zone_t *z, size_t alignment, size_t size) {
  return systemZone->memalign(systemZone, alignment, size);
}
static void standFree(malloc_zone_t *z, void *p) { systemZone->free(systemZone, p); }
static void standFreeSized(malloc_zone_t *z, void *p, size_t size) {
  systemZone->free_definite_size(systemZone, p, size);
}
static unsigned standBatchMalloc(malloc_zone_t *z, size_t size, void **blocks, unsigned count) {
  return systemZone->batch_malloc(systemZone, size, blocks, count);
}
static void standBatchFree(malloc_zone_t *z, void **blocks, unsigned count) {
  systemZone->batch_free(systemZone, blocks, count);
}
// Asked about itself it holds nothing: the system's zone, in the list too,
// tells of its own.
static boolean_t standClaims(malloc_zone_t *z, void *p) { return 0; }
static size_t standRelieve(malloc_zone_t *z, size_t goal) { return 0; }
static kern_return_t standList(task_t task, void *context, unsigned mask, vm_address_t zone,
                               memory_reader_t reader, vm_range_recorder_t recorder) {
  return KERN_SUCCESS;
}
static size_t standGoodSize(malloc_zone_t *z, size_t size) {
  return systemZone->introspect->good_size(systemZone, size);
}
static boolean_t standCheck(malloc_zone_t *z) { return 1; }
static void standPrint(malloc_zone_t *z, boolean_t verbose) {}
static void standLog(malloc_zone_t *z, void *p) {}
static void standNothing(malloc_zone_t *z) {}
static boolean_t standLocked(malloc_zone_t *z) { return 0; }
static void standCount(malloc_zone_t *z, malloc_statistics_t *count) {
  memset(count, 0, sizeof *count);
}

// Just before Chromium's framework is loaded. Where that fails the stand-in
// stays, and the next try finds it.
static void standInForSystemZone(void) {
  if (systemZone)
    return;
  static malloc_introspection_t inside = {.enumerator = standList,
                                          .good_size = standGoodSize,
                                          .check = standCheck,
                                          .print = standPrint,
                                          .log = standLog,
                                          .force_lock = standNothing,
                                          .force_unlock = standNothing,
                                          .statistics = standCount,
                                          .zone_locked = standLocked,
                                          .reinit_lock = standNothing};
  static malloc_zone_t stand = {.size = standSize,
                                .malloc = standMalloc,
                                .calloc = standCalloc,
                                .valloc = standValloc,
                                .free = standFree,
                                .realloc = standRealloc,
                                .destroy = standNothing,
                                .zone_name = "DelegatingDefaultZoneForPartitionAlloc",
                                .batch_malloc = standBatchMalloc,
                                .batch_free = standBatchFree,
                                .introspect = &inside,
                                .version = 10,
                                .memalign = standMemalign,
                                .free_definite_size = standFreeSized,
                                .pressure_relief = standRelieve,
                                .claimed_address = standClaims};
  // Made later, it would take Chromium's zone for the system's.
  malloc_default_purgeable_zone();
  vm_address_t *zones = NULL;
  unsigned count = 0;
  if (malloc_get_all_zones(mach_task_self(), NULL, &zones, &count) != KERN_SUCCESS || !count)
    return;
  systemZone = (malloc_zone_t *)zones[0];
  if (!systemZone->memalign || !systemZone->free_definite_size || !systemZone->batch_malloc ||
      !systemZone->batch_free)
    return;
  atomic_store(&answersForSystem, true);
  // The last zone of the list takes the place of one that goes.
  malloc_zone_register(&stand);
  malloc_zone_unregister(systemZone);
  malloc_zone_register(systemZone);
  atomic_store(&answersForSystem, false);
}
