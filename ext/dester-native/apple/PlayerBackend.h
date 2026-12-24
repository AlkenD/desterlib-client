#ifndef PlayerBackend_h
#define PlayerBackend_h

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * Callback invoked by the player bridge whenever it wants to notify Rust
 * of a state change, track list update, time tick, etc.
 *
 *   user : opaque pointer passed to dester_player_new(), returned unchanged
 *   name : event name (e.g. "state", "currentTime", "tracks", "volume")
 *   json : event payload as a UTF-8 JSON string
 *
 * Both `name` and `json` are only valid for the duration of the call.
 * Copy them if you need to keep them.
 */
typedef void (*EmitFn)(void *user, const char *name, const char *json);

/*
 * Create a player backend.
 *
 *   kind : backend selector, currently only "vlc"
 *   emit : callback for all events
 *   user : opaque context pointer handed back to `emit`
 *
 * Returns an opaque player handle, or NULL if `kind` is unknown.
 * Release with dester_player_free().
 */
void *dester_player_new(const char *kind, EmitFn emit, void *user);

/*
 * Get the player's view (NSView* on macOS, UIView* on iOS), for embedding.
 * The pointer is owned by the player; do not release it.
 */
void *dester_player_view(void *h);

/*
 * Set a property on the player.
 *
 *   name : property name ("src", "volume", "muted")
 *   json : property value as a JSON-encoded string
 */
void dester_player_set_prop(void *h, const char *name, const char *json);

/*
 * Invoke a command on the player.
 *
 *   name : command name ("play", "pause", "seek", "getTracks",
 *                        "audioTrack", "subtitleTrack", "subtitles")
 *   json : command arguments as a JSON-encoded string
 */
void dester_player_command(void *h, const char *name, const char *json);

/*
 * Tear down and release the player. Safe to call with NULL.
 */
void dester_player_free(void *h);

#ifdef __cplusplus
}
#endif

#endif /* PlayerBackend_h */
