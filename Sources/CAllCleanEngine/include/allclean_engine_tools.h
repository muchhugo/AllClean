// Engine functions the Mac tool pages call that engine/include/allclean_engine.h does not
// declare yet. The Rust side exports them (engine/src/ffi.rs). Repeating a declaration that
// matches is allowed in C, so this file keeps working once the main header lists them too;
// remove it then. Every string returned here must be released with allclean_free_string.
#ifndef ALLCLEAN_ENGINE_TOOLS_H
#define ALLCLEAN_ENGINE_TOOLS_H

#ifdef __cplusplus
extern "C" {
#endif

// Lists the Trash folders with size and item count. request_json is a TrashesRequest.
char *allclean_list_trashes(const char *request_json);

// Empties the chosen Trash folders for good. request_json is an EmptyTrashesRequest.
char *allclean_empty_trashes(const char *request_json);

// Lists what starts with the computer. request_json is a StartupRequest.
char *allclean_list_startup(const char *request_json);

// Turns one startup item on or off, reversibly. request_json is a SetStartupRequest.
char *allclean_set_startup(const char *request_json);

// Lists local git branches and linked worktrees in the project folders. request_json is a BranchesRequest.
char *allclean_list_branches(const char *request_json);

// Deletes merged branches with `git branch -d`. request_json is a DeleteBranchesRequest.
char *allclean_delete_branches(const char *request_json);

#ifdef __cplusplus
}
#endif

#endif
