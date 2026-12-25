use std::{
    ffi::{CStr, CString, OsStr, c_char, c_void},
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicI64, Ordering},
};

use libloading::Library;
use nsh_platform_windows::{ComponentContext, Components, NativeComponent, WindowPlacement};
use serde_json::{Value as JsonValue, json};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND},
        System::LibraryLoader::{GetModuleHandleW, SetDllDirectoryW},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
            WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

type Instance = *mut c_void;
type Media = *mut c_void;
type MediaPlayer = *mut c_void;
type EventManager = *mut c_void;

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
type PlayerSetTime = unsafe extern "C" fn(MediaPlayer, i64);
type AudioSetVolume = unsafe extern "C" fn(MediaPlayer, i32) -> i32;
type AudioSetMute = unsafe extern "C" fn(MediaPlayer, i32);

type TrackDescription = unsafe extern "C" fn(MediaPlayer) -> *mut TrackDescriptionNode;
type TrackGet = unsafe extern "C" fn(MediaPlayer) -> i32;
type TrackSet = unsafe extern "C" fn(MediaPlayer, i32) -> i32;
type TrackListRelease = unsafe extern "C" fn(*mut TrackDescriptionNode);

type PlayerEventManager = unsafe extern "C" fn(MediaPlayer) -> EventManager;
type EventCallback = unsafe extern "C" fn(*const LibVlcEvent, *mut c_void);
type EventAttach = unsafe extern "C" fn(EventManager, i32, EventCallback, *mut c_void) -> i32;
type EventDetach = unsafe extern "C" fn(EventManager, i32, EventCallback, *mut c_void);

#[repr(C)]
struct TrackDescriptionNode {
    id: i32,
    name: *mut c_char,
    next: *mut TrackDescriptionNode,
}

#[repr(C)]
struct LibVlcEvent {
    event_type: i32,
    _object: *mut c_void,
    data: EventData,
}

#[repr(C)]
union EventData {
    time: TimeEvent,
    length: TimeEvent,
    _alignment: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TimeEvent {
    value: i64,
}

const VLC_EVENT_PLAYING: i32 = 0x104;
const VLC_EVENT_PAUSED: i32 = 0x105;
const VLC_EVENT_STOPPED: i32 = 0x106;
const VLC_EVENT_END_REACHED: i32 = 0x109;
const VLC_EVENT_ERROR: i32 = 0x10A;
const VLC_EVENT_TIME_CHANGED: i32 = 0x10B;
const VLC_EVENT_LENGTH_CHANGED: i32 = 0x111;

const VLC_EVENTS: [i32; 7] = [
    VLC_EVENT_PLAYING,
    VLC_EVENT_PAUSED,
    VLC_EVENT_STOPPED,
    VLC_EVENT_END_REACHED,
    VLC_EVENT_ERROR,
    VLC_EVENT_TIME_CHANGED,
    VLC_EVENT_LENGTH_CHANGED,
];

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
    player_set_time: PlayerSetTime,
    audio_set_volume: AudioSetVolume,
    audio_set_mute: AudioSetMute,
    audio_get_tracks: TrackDescription,
    audio_get_track: TrackGet,
    audio_set_track: TrackSet,
    video_get_tracks: TrackDescription,
    video_get_track: TrackGet,
    video_set_track: TrackSet,
    track_list_release: TrackListRelease,
    player_event_manager: PlayerEventManager,
    event_attach: EventAttach,
    event_detach: EventDetach,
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
        let runtime_dir = dll.parent().expect("LibVLC DLL has no parent directory");

        let wide: Vec<u16> = OsStr::new(runtime_dir)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            SetDllDirectoryW(PCWSTR(wide.as_ptr()))
                .expect("Failed to configure LibVLC DLL search directory");
        }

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
                player_set_time: Self::load_symbol(&library, b"libvlc_media_player_set_time\0"),
                audio_set_volume: Self::load_symbol(&library, b"libvlc_audio_set_volume\0"),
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
                player_event_manager: Self::load_symbol(
                    &library,
                    b"libvlc_media_player_event_manager\0",
                ),
                event_attach: Self::load_symbol(&library, b"libvlc_event_attach\0"),
                event_detach: Self::load_symbol(&library, b"libvlc_event_detach\0"),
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

    candidates
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| {
            panic!(
                "Could not find {file}. Place the LibVLC runtime beside the app or in its vlc/ folder."
            )
        })
}

pub fn register(components: &Components) {
    components.register(
        "dester.player.vlc",
        Rc::new(|ctx: ComponentContext| -> Box<dyn NativeComponent> { Box::new(Player::new(ctx)) }),
    );
}

struct EventState {
    ctx: ComponentContext,
    last_time: AtomicI64,
    last_duration: AtomicI64,
}

impl EventState {
    fn new(ctx: ComponentContext) -> Self {
        Self {
            ctx,
            last_time: AtomicI64::new(-1),
            last_duration: AtomicI64::new(-1),
        }
    }

    fn reset(&self) {
        self.last_time.store(-1, Ordering::Relaxed);
        self.last_duration.store(-1, Ordering::Relaxed);
    }
}

unsafe extern "C" fn vlc_event_callback(event: *const LibVlcEvent, user_data: *mut c_void) {
    if event.is_null() || user_data.is_null() {
        return;
    }

    let state = unsafe { &*(user_data as *const EventState) };
    let event = unsafe { &*event };

    match event.event_type {
        VLC_EVENT_PLAYING => {
            state.ctx.emit("state", json!({ "state": "playing" }));
        }
        VLC_EVENT_PAUSED => {
            state.ctx.emit("state", json!({ "state": "paused" }));
        }
        VLC_EVENT_STOPPED | VLC_EVENT_END_REACHED => {
            state.ctx.emit("state", json!({ "state": "stopped" }));
        }
        VLC_EVENT_ERROR => {
            state.ctx.emit("state", json!({ "state": "error" }));
        }
        VLC_EVENT_TIME_CHANGED => {
            let ms = unsafe { event.data.time.value };

            if ms >= 0 && state.last_time.swap(ms, Ordering::Relaxed) != ms {
                state.ctx.emit("currentTime", json!({ "ms": ms }));
            }
        }
        VLC_EVENT_LENGTH_CHANGED => {
            let ms = unsafe { event.data.length.value };

            if ms >= 0 && state.last_duration.swap(ms, Ordering::Relaxed) != ms {
                state.ctx.emit("duration", json!({ "ms": ms }));
            }
        }
        _ => {}
    }
}

struct Player {
    ctx: ComponentContext,
    hwnd: HWND,
    api: Api,
    instance: Instance,
    player: MediaPlayer,
    event_manager: EventManager,
    event_state: Box<EventState>,
    src: Option<String>,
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
                GetModuleHandleW(None)
                    .ok()
                    .map(|module| HINSTANCE(module.0)),
                None,
            )
            .expect("Cannot create VLC child window")
        };

        let api = Api::load();

        let plugin_dir = find_runtime_file("libvlc.dll")
            .parent()
            .expect("LibVLC DLL has no parent directory")
            .join("plugins");

        if !plugin_dir.is_dir() {
            panic!(
                "LibVLC plugin directory not found: {}",
                plugin_dir.display()
            );
        }

        let title_arg = CString::new("--no-video-title-show").unwrap();
        let cache_arg = CString::new("--no-plugins-cache").unwrap();

        let args = [title_arg.as_ptr(), cache_arg.as_ptr()];

        let instance = unsafe { (api.new)(args.len() as i32, args.as_ptr()) };
        assert!(!instance.is_null(), "libvlc_new failed");

        let player = unsafe { (api.player_new)(instance) };
        assert!(!player.is_null(), "libvlc_media_player_new failed");

        unsafe {
            (api.player_set_hwnd)(player, hwnd.0 as *mut c_void);
        }

        let event_manager = unsafe { (api.player_event_manager)(player) };
        assert!(!event_manager.is_null(), "Cannot get LibVLC event manager");

        let event_state = Box::new(EventState::new(ctx.clone()));

        let user_data = (&*event_state as *const EventState)
            .cast_mut()
            .cast::<c_void>();

        let mut attached = Vec::new();

        for event_type in VLC_EVENTS {
            let result = unsafe {
                (api.event_attach)(event_manager, event_type, vlc_event_callback, user_data)
            };

            if result != 0 {
                for attached_type in attached {
                    unsafe {
                        (api.event_detach)(
                            event_manager,
                            attached_type,
                            vlc_event_callback,
                            user_data,
                        );
                    }
                }

                panic!("Failed to attach LibVLC event: {event_type}");
            }

            attached.push(event_type);
        }

        Self {
            ctx,
            hwnd,
            api,
            instance,
            player,
            event_manager,
            event_state,
            src: None,
            volume: 100,
            muted: false,
        }
    }

    fn emit(&self, name: &str, value: JsonValue) {
        self.ctx.emit(name, value);
    }

    fn load(&mut self, src: &str) {
        let Ok(uri) = CString::new(src) else {
            return;
        };

        self.event_state.reset();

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
        if at.is_none() {
            unsafe {
                (self.api.player_pause)(self.player);
            }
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
                        unsafe {
                            (self.api.player_stop)(self.player);
                        }

                        self.src = None;
                        self.emit("state", json!({ "state": "stopped" }));
                    }
                }
            }
            "volume" => {
                if let Some(volume) = value.and_then(JsonValue::as_f64) {
                    self.volume = volume.round().clamp(0.0, 100.0) as i32;

                    unsafe {
                        (self.api.audio_set_volume)(self.player, self.volume);
                    }

                    self.emit("volume", json!({ "volume": self.volume }));
                }
            }
            "muted" => {
                if let Some(muted) = value.and_then(JsonValue::as_bool) {
                    self.muted = muted;

                    unsafe {
                        (self.api.audio_set_mute)(self.player, muted as i32);
                    }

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

                if result != 0 {
                    self.emit("state", json!({ "state": "error" }));
                }
            }
            "pause" => unsafe {
                (self.api.player_pause)(self.player);
            },
            "stop" => unsafe {
                (self.api.player_stop)(self.player);
            },
            "seek" => {
                if let Some(ms) = args.get("ms").and_then(JsonValue::as_i64) {
                    unsafe {
                        (self.api.player_set_time)(self.player, ms);
                    }
                }
            }
            "getTracks" => self.tracks(),
            "audioTrack" => {
                if let Some(id) = Self::arg_id(args) {
                    unsafe {
                        (self.api.audio_set_track)(self.player, id);
                    }

                    self.tracks();
                }
            }
            "subtitleTrack" => {
                if let Some(id) = Self::arg_id(args) {
                    unsafe {
                        (self.api.video_set_track)(self.player, id);
                    }

                    self.tracks();
                }
            }
            "subtitles" => {
                if args.get("enabled").and_then(JsonValue::as_bool) == Some(false) {
                    unsafe {
                        (self.api.video_set_track)(self.player, -1);
                    }

                    self.tracks();
                }
            }
            _ => {}
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let user_data = (&*self.event_state as *const EventState)
            .cast_mut()
            .cast::<c_void>();

        unsafe {
            for event_type in VLC_EVENTS {
                (self.api.event_detach)(
                    self.event_manager,
                    event_type,
                    vlc_event_callback,
                    user_data,
                );
            }

            (self.api.player_stop)(self.player);
            (self.api.player_release)(self.player);
            (self.api.release_instance)(self.instance);

            let _ = DestroyWindow(self.hwnd);
        }
    }
}
