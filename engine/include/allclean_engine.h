// AllClean engine, C interface. Data goes in and out as JSON text (UTF-8).
// Every string returned here must be released with allclean_free_string.
#ifndef ALLCLEAN_ENGINE_H
#define ALLCLEAN_ENGINE_H

#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef void (*allclean_progress_fn)(const char *message, void *context);

// Scans the disk. request_json is a ScanRequest; returns a ScanResult or {"error": "..."}.
// Blocks until done; call it off the main thread. progress may be NULL.
char *allclean_scan(const char *request_json, allclean_progress_fn progress, void *context);

// Moves items to the Trash. request_json is a TrashRequest; returns a TrashResult.
char *allclean_move_to_trash(const char *request_json);

// Default "never delete" rules and project folders. lang is a tag like "pt-BR".
char *allclean_defaults(const char *lang);

bool allclean_has_full_disk_access(void);

char *allclean_engine_version(void);

void allclean_free_string(char *s);

#ifdef __cplusplus
}
#endif

#endif
