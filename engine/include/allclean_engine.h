// AllClean engine, C interface. Data goes in and out as JSON text (UTF-8).
// Every string returned here must be released with allclean_free_string.
#ifndef ALLCLEAN_ENGINE_H
#define ALLCLEAN_ENGINE_H

#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef void (*allclean_progress_fn)(const char *message, void *context);

// A flag that stops a running scan. Free it only after the scan that uses it has returned.
typedef struct CancelToken allclean_cancel_token;
allclean_cancel_token *allclean_cancel_token_new(void);
void allclean_cancel_token_cancel(const allclean_cancel_token *token);
void allclean_cancel_token_free(allclean_cancel_token *token);

// Scans the disk. request_json is a ScanRequest; returns a ScanResult or {"error": "..."}.
// Blocks until done; call it off the main thread. progress may be NULL.
char *allclean_scan(const char *request_json, allclean_progress_fn progress, void *context);

// Same as allclean_scan, but stops soon after token is cancelled. The result then has
// "cancelled": true and no items. token may be NULL.
char *allclean_scan_cancellable(const char *request_json, allclean_progress_fn progress, void *context,
                                const allclean_cancel_token *token);

// Lists installed apps with the files they keep in the Library. request_json is an AppsRequest;
// returns an AppsResult. Blocks; call it off the main thread.
char *allclean_list_apps(const char *request_json, allclean_progress_fn progress, void *context);

// Same as allclean_list_apps, but stops soon after token is cancelled. The result then has
// "cancelled": true and no apps. token may be NULL.
char *allclean_list_apps_cancellable(const char *request_json, allclean_progress_fn progress, void *context,
                                     const allclean_cancel_token *token);

// Removes what an app left outside the home folder (launch daemons, helper tools, its folder in
// /Library/Application Support, receipts) behind one administrator password prompt. request_json
// is a SystemRemovalRequest; returns a SystemRemovalResult. Items the uninstaller doesn't find
// for that app are refused. Blocks until the person answers; call it off the main thread.
char *allclean_remove_system_leftovers(const char *request_json);

// Stops the person's launch agents among the given files in ~/Library/LaunchAgents, before an
// uninstall moves them to the Trash. request_json is an UnloadAgentsRequest; returns an
// UnloadAgentsResult.
char *allclean_unload_launch_agents(const char *request_json);

// Removes the folder an uninstalled app sat in (like /Applications/Adobe X) once it holds
// nothing but a .DS_Store. request_json is an EmptyFolderRequest; returns an EmptyFolderResult.
char *allclean_remove_empty_app_folder(const char *request_json);

// Finds big files in the home folder, or on another mounted disk given as "root".
// request_json is a LargeFilesRequest; returns a
// LargeFilesResult. Blocks; call it off the main thread.
char *allclean_find_large_files(const char *request_json, allclean_progress_fn progress, void *context);

// Moves items to the Trash, or deletes them for good when "permanent" is true. request_json is a
// TrashRequest; returns a TrashResult. Items outside the places AllClean cleans, or on the
// "never delete" list, are refused either way.
char *allclean_move_to_trash(const char *request_json);

// Empties from the Trash only what one cleanup moved there, or puts it back where it was.
// request_json is {"receipt": id}, with the "receipt" a TrashResult gave; returns a
// ReceiptOutcome ({"done", "failed", "gone"}: original paths). Anything else in the Trash,
// and anything no longer there as AllClean left it, is never touched.
char *allclean_empty_from_trash(const char *request_json);
char *allclean_put_back(const char *request_json);

// What a periodic check should post: a low space alert, once per episode, or a weekly
// reminder to scan. request_json is a WatchRequest ({"free", "total", "lowSpaceAlerted", "now",
// "lastScan", "lastReminder"}); returns a WatchVerdict. Never scans or cleans.
char *allclean_watch(const char *request_json);

// Default "never delete" rules and project folders. lang is a tag like "pt-BR".
char *allclean_defaults(const char *lang);

bool allclean_has_full_disk_access(void);

char *allclean_engine_version(void);

void allclean_free_string(char *s);

// Lists the mounted disks. request_json is a VolumesRequest; returns a VolumesResult. Only reads.
char *allclean_list_volumes(const char *request_json);

// Maps where the space goes under the home folder or another mounted disk. request_json is a
// DiskMapRequest; returns a DiskMapResult. Stops soon after token is cancelled (the result then
// has "cancelled": true). token may be NULL. Blocks; call it off the main thread. Only reads.
char *allclean_disk_map(const char *request_json, allclean_progress_fn progress, void *context,
                        const allclean_cancel_token *token);

// Finds files with exactly the same contents under the home folder or another mounted disk.
// request_json is a DuplicatesRequest; returns a DuplicatesResult. Stops soon after token is
// cancelled (the result then has "cancelled": true). token may be NULL. Blocks; call it off
// the main thread. Only reads: it suggests a copy to keep but never picks any for removal.
char *allclean_find_duplicates(const char *request_json, allclean_progress_fn progress, void *context,
                               const allclean_cancel_token *token);

// Lists the Trash folders with size and item count. request_json is a TrashesRequest. Only reads.
char *allclean_list_trashes(const char *request_json);

// Empties the chosen Trash folders for good. request_json is an EmptyTrashesRequest.
char *allclean_empty_trashes(const char *request_json);

// Lists what starts with the computer. request_json is a StartupRequest. Only reads.
char *allclean_list_startup(const char *request_json);

// Turns one startup item on or off, reversibly. request_json is a SetStartupRequest.
char *allclean_set_startup(const char *request_json);

// Lists local git branches and linked worktrees in the project folders. request_json is a
// BranchesRequest. Only reads; git runs with hooks and repository commands turned off.
char *allclean_list_branches(const char *request_json);

// Deletes fully merged branches with `git branch -d`. request_json is a DeleteBranchesRequest.
char *allclean_delete_branches(const char *request_json);

// Short summaries of what the tools would find in the home folder: large files, repeated
// copies, merged branches and idle worktrees, and the biggest folders. request_json is a
// ReviewRequest whose "steps" choose which ones; returns a ReviewSummary. Each step has a time
// budget and is left out when it runs out. Stops soon after token is cancelled (the result
// then has "cancelled": true). token may be NULL. Blocks; call it off the main thread. Only reads.
char *allclean_review_summary(const char *request_json, const allclean_cancel_token *token);

// The full lists behind the review: large files, repeated copies, and git branches and worktrees.
// request_json is a ReviewRequest whose "steps" choose which ones; returns a ReviewFindings. A step
// that runs out of its time budget is named in "timedOut" and has no list. progress gets the place
// being read and may be NULL. Stops soon after token is cancelled (the result then has
// "cancelled": true). token may be NULL. Blocks; call it off the main thread. Only reads.
char *allclean_review_findings(const char *request_json, allclean_progress_fn progress, void *context,
                               const allclean_cancel_token *token);

#ifdef __cplusplus
}
#endif

#endif
