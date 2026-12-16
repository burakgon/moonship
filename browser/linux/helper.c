// Chromium's zygote, renderer, GPU and utility processes start here, beside
// the framework. Chromium enters the Linux sandbox itself, with user
// namespaces and seccomp, before any of them reads web content.
#include "include/capi/cef_app_capi.h"
#include <stdio.h>
#include <string.h>

// Chromium gives each process it forks from the zygote a stack guard of its
// own. A main that checked the guard it began with would end them as crashes.
__attribute__((no_stack_protector)) int main(int argc, char **argv) {
  const char *actual = cef_api_hash(CEF_API_VERSION, 0);
  if (!actual || strcmp(actual, CEF_API_HASH_PLATFORM))
    return 7;
  int child = 0;
  for (int i = 1; i < argc; i++)
    if (!strncmp(argv[i], "--type=", 7))
      child = 1;
  // Only Moonship starts this program. It is never a browser of its own.
  if (!child) {
    fputs("moonship-helper is started by Moonship\n", stderr);
    return 2;
  }
  cef_main_args_t args = {argc, argv};
  int code = cef_execute_process(&args, NULL, NULL);
  return code < 0 ? 2 : code;
}
