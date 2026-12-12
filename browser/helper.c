// Chromium renderer, GPU and utility subprocesses enter the CEF sandbox before loading the
// framework.
#include "include/capi/cef_app_capi.h"
#include "include/cef_sandbox_mac.h"
#include <dlfcn.h>
#include <mach-o/dyld.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
  char exe[PATH_MAX], base[PATH_MAX], library[PATH_MAX], sandbox[PATH_MAX];
  uint32_t size = sizeof(exe);
  if (_NSGetExecutablePath(exe, &size) || !strrchr(exe, '/'))
    return 2;
  *strrchr(exe, '/') = 0;
  int len = snprintf(base, sizeof(base), "%s/../../../Chromium Embedded Framework.framework", exe);
  if (len < 0 || len > PATH_MAX - 50)
    return 2;
  snprintf(sandbox, sizeof(sandbox), "%s/Libraries/libcef_sandbox.dylib", base);
  snprintf(library, sizeof(library), "%s/Chromium Embedded Framework", base);
  void *sb = dlopen(sandbox, RTLD_LOCAL | RTLD_FIRST | RTLD_LAZY);
  if (!sb) {
    fprintf(stderr, "%s\n", dlerror());
    return 3;
  }
  __typeof__(&cef_sandbox_initialize) start = dlsym(sb, "cef_sandbox_initialize");
  __typeof__(&cef_sandbox_destroy) finish = dlsym(sb, "cef_sandbox_destroy");
  if (!start || !finish)
    return 4;
  void *context = start(argc, argv);
  if (!context) {
    fputs("CEF sandbox unavailable\n", stderr);
    return 5;
  }
  void *lib = dlopen(library, RTLD_LOCAL | RTLD_FIRST | RTLD_LAZY);
  if (!lib) {
    fprintf(stderr, "%s\n", dlerror());
    return 6;
  }
  __typeof__(&cef_api_hash) hash = dlsym(lib, "cef_api_hash");
  __typeof__(&cef_execute_process) run = dlsym(lib, "cef_execute_process");
  const char *actual = hash ? hash(CEF_API_VERSION, 0) : NULL;
  if (!actual || strcmp(actual, CEF_API_HASH_PLATFORM) || !run)
    return 7;
  cef_main_args_t args = {argc, argv};
  int code = run(&args, NULL, NULL);
  finish(context);
  return code;
}
