use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::PathBuf,
    rc::Rc,
};

use libloading::Library;
use nsh_platform_windows::{ComponentContext, Components, NativeComponent, WindowPlacement};
use serde_json::{Value as JsonValue, json};
use windows::{
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
            WS_POPUP,
        },
    },
    core::w,
};

type Instance = *mut c_void;
type Media = *mut c_void;
type MediaPlayer = *mut c_void;

type New = unsafe extern "C" fn(i32, *const *const c_char) -> Instance;
type ReleaseInstance = unsafe extern "C" fn(Instance);
type MediaNewLocation = unsafe extern "C" fn(Instance, *const c_char) -> Media;
type MediaRelease = unsafe extern "C" fn(Media);
type PlayerNew = unsafe extern "C" fn(Instance) -> MediaPlayer;
type PlayerRelease = unsafe extern "C" fn(MediaPlayer);
type PlayerSetMedia = unsafe extern "C" fn(MediaPlayer, Media);
type PlayerSetHwnd = unsafe extern "C" fn(MediaPlayer, *mut c_void);
type PlayerPlay = unsafe extern "C" fn(MediaPlayer) -> i32;
type PlayerPause = unsafe extern "C" fn(MediaPlayer);
type PlayerStop = unsafe extern "C" fn(MediaPlayer);
type PlayerIsPlaying = unsafe extern "C" fn(MediaPlayer) -> i32;
type PlayerGetTime = unsafe extern "C" fn(MediaPlayer) -> i64;
type PlayerGetLength = unsafe extern "C" fn(MediaPlayer) -> i64;
type PlayerSetTime = unsafe extern "C" fn(MediaPlayer, i64);
type AudioGetVolume = unsafe extern "C" fn(MediaPlayer) -> i32;
type AudioSetVolume = unsafe extern "C" fn(MediaPlayer, i32) -> i32;
type AudioGetMute = unsafe extern "C" fn(MediaPlayer) -> i32;
type AudioSetMute = unsafe extern "C" fn(MediaPlayer, i32);
type TrackDescription = unsafe extern "C" fn(MediaPlayer) -> *mut TrackDescriptionNode;
type TrackGet = unsafe extern "C" fn(MediaPlayer) -> i32;
type TrackSet = unsafe extern "C" fn(MediaPlayer, i32) -> i32;
type TrackListRelease = unsafe extern "C" fn(*mut TrackDescriptionNode);

#[repr(C)]
struct TrackDescriptionNode {
    id: i32,
    name: *mut c_char,
    next: *mut TrackDescriptionNode,
}

struct Api {
    _library: Library,
    new: New,
    release_instance: ReleaseInstance,
    media_new_location: MediaNewLocation,
    media_release: MediaRelease,
    player_new: PlayerNew,
    player_release: PlayerRelease,
    player_set_media: PlayerSetMedia,
    player_set_hwnd: PlayerSetHwnd,
    player_play: PlayerPlay,
    player_pause: PlayerPause,
    player_stop: PlayerStop,
    player_is_playing: PlayerIsPlaying,
    player_get_time: PlayerGetTime,
    player_get_length: PlayerGetLength,
    player_set_time: PlayerSetTime,
    audio_get_volume: AudioGetVolume,
    audio_set_volume: AudioSetVolume,
    audio_get_mute: AudioGetMute,
    audio_set_mute: AudioSetMute,
    audio_get_tracks: TrackDescription,
    audio_get_track: TrackGet,
    audio_set_track: TrackSet,
    video_get_tracks: TrackDescription,
    video_get_track: TrackGet,
    video_set_track: TrackSet,
    track_list_release: TrackListRelease,
}

impl Api {
    unsafe fn load_symbol<T: Copy>(library: &Library, name: &[u8]) -> T {
        unsafe {
            *library.get::<T>(name).unwrap_or_else(|e| {
                panic!(
                    "Missing LibVLC symbol {}: {e}",
                    String::from_utf8_lossy(name)
                )
            })
        }
    }

    fn load() -> Self {
        let dll = find_runtime_file("libvlc.dll");
        let library = unsafe {
            Library::new(&dll).unwrap_or_else(|e| panic!("Cannot load {}: {e}", dll.display()))
        };

        unsafe {
            Self {
                new: Self::load_symbol(&library, b"libvlc_new\0"),
                release_instance: Self::load_symbol(&library, b"libvlc_release\0"),
                media_new_location: Self::load_symbol(&library, b"libvlc_media_new_location\0"),
                media_release: Self::load_symbol(&library, b"libvlc_media_release\0"),
                player_new: Self::load_symbol(&library, b"libvlc_media_player_new\0"),
                player_release: Self::load_symbol(&library, b"libvlc_media_player_release\0"),
                player_set_media: Self::load_symbol(&library, b"libvlc_media_player_set_media\0"),
                player_set_hwnd: Self::load_symbol(&library, b"libvlc_media_player_set_hwnd\0"),
                player_play: Self::load_symbol(&library, b"libvlc_media_player_play\0"),
                player_pause: Self::load_symbol(&library, b"libvlc_media_player_pause\0"),
                player_stop: Self::load_symbol(&library, b"libvlc_media_player_stop\0"),
                player_is_playing: Self::load_symbol(&library, b"libvlc_media_player_is_playing\0"),
                player_get_time: Self::load_symbol(&library, b"libvlc_media_player_get_time\0"),
                player_get_length: Self::load_symbol(&library, b"libvlc_media_player_get_length\0"),
                player_set_time: Self::load_symbol(&library, b"libvlc_media_player_set_time\0"),
                audio_get_volume: Self::load_symbol(&library, b"libvlc_audio_get_volume\0"),
                audio_set_volume: Self::load_symbol(&library, b"libvlc_audio_set_volume\0"),
                audio_get_mute: Self::load_symbol(&library, b"libvlc_audio_get_mute\0"),
                audio_set_mute: Self::load_symbol(&library, b"libvlc_audio_set_mute\0"),
                audio_get_tracks: Self::load_symbol(
                    &library,
                    b"libvlc_audio_get_track_description\0",
                ),
                audio_get_track: Self::load_symbol(&library, b"libvlc_audio_get_track\0"),
                audio_set_track: Self::load_symbol(&library, b"libvlc_audio_set_track\0"),
                video_get_tracks: Self::load_symbol(
                    &library,
                    b"libvlc_video_get_spu_description\0",
                ),
                video_get_track: Self::load_symbol(&library, b"libvlc_video_get_spu\0"),
                video_set_track: Self::load_symbol(&library, b"libvlc_video_set_spu\0"),
                track_list_release: Self::load_symbol(
                    &library,
                    b"libvlc_track_description_list_release\0",
                ),
                _library: library,
            }
        }
    }
}

fn find_runtime_file(file: &str) -> PathBuf {
    let mut candidates = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join(file));
            candidates.push(parent.join("vlc").join(file));
            candidates.push(parent.join("vendor/windows/x86_64").join(file));
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("vendor/windows/x86_64").join(file));
    }

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("../../vendor/windows/x86_64").join(file));

    candidates.into_iter().find(|path| path.is_file()).unwrap_or_else(|| {
        panic!("Could not find {file}. Place the LibVLC runtime beside the app or in its vlc/ folder.")
    })
}

pub fn register(components: &Components) {
    components.register(
        "dester.player.vlc",
        Rc::new(|ctx: ComponentContext| -> Box<dyn NativeComponent> { Box::new(Player::new(ctx)) }),
    );
}

struct Player {
    ctx: ComponentContext,
    hwnd: HWND,
    api: Api,
    instance: Instance,
    player: MediaPlayer,
    src: Option<String>,
    last_time: i64,
    last_duration: i64,
    last_playing: Option<bool>,
    volume: i32,
    muted: bool,
}

impl Player {
    fn new(ctx: ComponentContext) -> Self {
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                None,
                None,
                GetModuleHandleW(None).ok(),
                None,
            )
            .expect("Cannot create VLC child window")
        };

        let api = Api::load();
        let plugin_dir = find_runtime_file("plugins")
            .parent()
            .unwrap()
            .join("plugins");
        let plugin_arg = CString::new(format!("--plugin-path={}", plugin_dir.display())).unwrap();
        let title_arg = CString::new("--no-video-title-show").unwrap();
        let args = [plugin_arg.as_ptr(), title_arg.as_ptr()];

        let instance = unsafe { (api.new)(args.len() as i32, args.as_ptr()) };
        assert!(!instance.is_null(), "libvlc_new failed");

        let player = unsafe { (api.player_new)(instance) };
        assert!(!player.is_null(), "libvlc_media_player_new failed");

        unsafe { (api.player_set_hwnd)(player, hwnd.0 as *mut c_void) };

        Self {
            ctx,
            hwnd,
            api,
            instance,
            player,
            src: None,
            last_time: -1,
            last_duration: -1,
            last_playing: None,
            volume: 100,
            muted: false,
        }
    }

    fn emit(&self, name: &str, value: JsonValue) {
        self.ctx.emit(name, value);
    }

    fn emit_state(&mut self) {
        let playing = unsafe { (self.api.player_is_playing)(self.player) != 0 };
        if self.last_playing == Some(playing) {
            return;
        }
        self.last_playing = Some(playing);
        self.emit(
            "state",
            json!({ "state": if playing { "playing" } else { "paused" } }),
        );
    }

    fn emit_position(&mut self) {
        let time = unsafe { (self.api.player_get_time)(self.player) };
        let duration = unsafe { (self.api.player_get_length)(self.player) };

        if time >= 0 && time != self.last_time {
            self.last_time = time;
            self.emit("currentTime", json!({ "ms": time }));
        }

        if duration >= 0 && duration != self.last_duration {
            self.last_duration = duration;
            self.emit("duration", json!({ "ms": duration }));
        }
    }

    fn load(&mut self, src: &str) {
        let Ok(uri) = CString::new(src) else {
            return;
        };

        unsafe {
            (self.api.player_stop)(self.player);

            let media = (self.api.media_new_location)(self.instance, uri.as_ptr());
            if media.is_null() {
                self.emit("state", json!({ "state": "error" }));
                return;
            }

            (self.api.player_set_media)(self.player, media);
            (self.api.media_release)(media);
            (self.api.player_set_hwnd)(self.player, self.hwnd.0 as *mut c_void);
        }

        self.src = Some(src.to_owned());
        self.last_time = -1;
        self.last_duration = -1;
        self.last_playing = None;
    }

    fn tracks(&self) {
        let mut result = Vec::new();

        unsafe {
            let audio_selected = (self.api.audio_get_track)(self.player);
            let audio = (self.api.audio_get_tracks)(self.player);
            let mut item = audio;
            while !item.is_null() {
                let track = &*item;
                let title = if track.name.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(track.name).to_string_lossy().into_owned()
                };
                result.push(json!({
                    "id": track.id,
                    "type": "audio",
                    "title": title,
                    "selected": track.id == audio_selected
                }));
                item = track.next;
            }
            if !audio.is_null() {
                (self.api.track_list_release)(audio);
            }

            let subtitle_selected = (self.api.video_get_track)(self.player);
            let subtitles = (self.api.video_get_tracks)(self.player);
            let mut item = subtitles;
            while !item.is_null() {
                let track = &*item;
                let title = if track.name.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(track.name).to_string_lossy().into_owned()
                };
                result.push(json!({
                    "id": track.id,
                    "type": "sub",
                    "title": title,
                    "selected": track.id == subtitle_selected
                }));
                item = track.next;
            }
            if !subtitles.is_null() {
                (self.api.track_list_release)(subtitles);
            }
        }

        self.emit("tracks", json!({ "tracks": result }));
    }

    fn arg_id(args: &JsonValue) -> Option<i32> {
        args.get("id")
            .and_then(JsonValue::as_i64)
            .map(|id| id as i32)
            .or_else(|| args.as_i64().map(|id| id as i32))
    }
}

impl NativeComponent for Player {
    fn window(&self) -> Option<HWND> {
        Some(self.hwnd)
    }

    fn window_placed(&mut self, at: Option<WindowPlacement>) {
        // NSH owns the child window's size, position, and visibility.
        if at.is_none() {
            unsafe { (self.api.player_pause)(self.player) };
            self.last_playing = None;
        }
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        match name {
            "src" => {
                let src = value.and_then(JsonValue::as_str);
                if src != self.src.as_deref() {
                    if let Some(src) = src {
                        self.load(src);
                    } else {
                        unsafe { (self.api.player_stop)(self.player) };
                        self.src = None;
                        self.emit("state", json!({ "state": "stopped" }));
                    }
                }
            }
            "volume" => {
                if let Some(volume) = value.and_then(JsonValue::as_f64) {
                    self.volume = volume.round().clamp(0.0, 100.0) as i32;
                    unsafe { (self.api.audio_set_volume)(self.player, self.volume) };
                    self.emit("volume", json!({ "volume": self.volume }));
                }
            }
            "muted" => {
                if let Some(muted) = value.and_then(JsonValue::as_bool) {
                    self.muted = muted;
                    unsafe { (self.api.audio_set_mute)(self.player, muted as i32) };
                    self.emit("muted", json!({ "muted": muted }));
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, name: &str, args: &JsonValue) {
        match name {
            "play" => {
                let result = unsafe { (self.api.player_play)(self.player) };
                if result == 0 {
                    self.last_playing = None;
                    self.emit_state();
                    self.emit_position();
                } else {
                    self.emit("state", json!({ "state": "error" }));
                }
            }
            "pause" => {
                unsafe { (self.api.player_pause)(self.player) };
                self.last_playing = None;
                self.emit("state", json!({ "state": "paused" }));
            }
            "stop" => {
                unsafe { (self.api.player_stop)(self.player) };
                self.last_playing = None;
                self.emit("state", json!({ "state": "stopped" }));
            }
            "seek" => {
                if let Some(ms) = args.get("ms").and_then(JsonValue::as_i64) {
                    unsafe { (self.api.player_set_time)(self.player, ms) };
                    self.last_time = -1;
                    self.emit_position();
                }
            }
            "getTracks" => self.tracks(),
            "audioTrack" => {
                if let Some(id) = Self::arg_id(args) {
                    unsafe { (self.api.audio_set_track)(self.player, id) };
                    self.tracks();
                }
            }
            "subtitleTrack" => {
                if let Some(id) = Self::arg_id(args) {
                    unsafe { (self.api.video_set_track)(self.player, id) };
                    self.tracks();
                }
            }
            "subtitles" => {
                if args.get("enabled").and_then(JsonValue::as_bool) == Some(false) {
                    unsafe { (self.api.video_set_track)(self.player, -1) };
                    self.tracks();
                }
            }
            _ => {}
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            (self.api.player_stop)(self.player);
            (self.api.player_release)(self.player);
            (self.api.release_instance)(self.instance);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
