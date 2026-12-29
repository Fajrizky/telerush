#include <dlfcn.h>
#include <libproc.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int32_t telerush_tdlib_probe(void) {
    static const char suffix[] = "/prototypes/blood/.cache/telerush-blood";
    static const char library[] = "/native/tdlib/.cache/build-1.8.72/libtdjson.1.8.72.dylib";
    char path[PROC_PIDPATHINFO_MAXSIZE];
    if (proc_pidpath(getpid(), path, sizeof path) <= 0 || path[0] != '/') return 1;
    size_t len = strlen(path);
    if (len < sizeof suffix) return 1;
    size_t root = len - (sizeof suffix - 1);
    if (strcmp(path + root, suffix) || root + sizeof library > sizeof path) return 1;
    memcpy(path + root, library, sizeof library);
    char resolved[PATH_MAX];
    if (!realpath(path, resolved) || strcmp(path, resolved)) return 1;

    // Keep the dlopen reference until process exit, including during the GUI run.
    void *handle = dlopen(path, RTLD_NOW | RTLD_LOCAL | RTLD_FIRST);
    if (!handle) return 1;
    const char *(*execute)(const char *) = dlsym(handle, "td_execute");
    if (!execute) return 1;
    const char *response = execute("{\"@type\":\"getTextEntities\",\"text\":\"Hello #layang\"}");
    const char expected[] = "{\"@type\":\"textEntities\",\"entities\":[{\"@type\":\"textEntity\","
                            "\"offset\":6,\"length\":7,\"type\":{\"@type\":\"textEntityTypeHashtag\"}}]}";
    if (!response || strcmp(response, expected)) return 1;
    return puts("TELERUSH_TDLIB_OK") == EOF || fflush(stdout) != 0;
}
