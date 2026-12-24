use nsh_core::prelude::*;
use serde_json::Value as JsonValue;
use std::ffi::{CStr, CString, c_char, c_void};

#[cfg(target_os = "ios")]
use nsh_platform_ios::{ComponentContext, Components, NativeComponent};

#[cfg(target_os = "macos")]
use nsh_platform_macos::{ComponentContext, Components, NativeComponent};

use objc2::rc::Retained;

#[cfg(target_os = "ios")]
use objc2_ui_kit::UIView;

#[cfg(target_os = "macos")]
use objc2_app_kit::NSView;

#[cfg(target_os = "ios")]
type PlatformView = UIView;

#[cfg(target_os = "macos")]
type PlatformView = NSView;

#[native_module("dester/native")]
fn native(_registry: &mut Registry) {}

// Component registration

#[cfg(target_os = "macos")]
#[native_components(macos)]
fn components(components: &Components) {
    use std::rc::Rc;

    components.register(
        "dester.player.vlc",
        Rc::new(|ctx: ComponentContext| -> Box<dyn NativeComponent> {
            Box::new(Player::new(PlayerBackend::Vlc, ctx))
        }),
    );
}

#[cfg(target_os = "ios")]
#[native_components(ios)]
fn components(components: &Components) {
    use std::rc::Rc;

    components.register(
        "dester.player.vlc",
        Rc::new(|ctx: ComponentContext| -> Box<dyn NativeComponent> {
            Box::new(Player::new(PlayerBackend::Vlc, ctx))
        }),
    );
}

// Player backend

#[derive(Clone, Copy, Debug)]
enum PlayerBackend {
    Vlc,
}

impl PlayerBackend {
    const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Vlc => c"vlc",
        }
    }
}

// FFI bridge

type EmitFn = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);

unsafe extern "C" {
    fn dester_player_new(kind: *const c_char, emit: EmitFn, user: *mut c_void) -> *mut c_void;

    fn dester_player_view(handle: *mut c_void) -> *mut c_void;

    fn dester_player_set_prop(handle: *mut c_void, name: *const c_char, json: *const c_char);

    fn dester_player_command(handle: *mut c_void, name: *const c_char, json: *const c_char);

    fn dester_player_free(handle: *mut c_void);
}

// Component context callback wrapper

struct SendCtx(ComponentContext);

unsafe impl Send for SendCtx {}
unsafe impl Sync for SendCtx {}

unsafe extern "C" fn emit_trampoline(user: *mut c_void, name: *const c_char, json: *const c_char) {
    if user.is_null() || name.is_null() || json.is_null() {
        return;
    }

    let ctx = unsafe { &*(user as *const SendCtx) };

    let name = unsafe { CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned();

    let json_str = unsafe { CStr::from_ptr(json) }
        .to_string_lossy()
        .into_owned();

    let value: JsonValue = serde_json::from_str(&json_str).unwrap_or(JsonValue::Null);

    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ctx.0.emit(&name, value);
    }));
}

// Player

struct Player {
    handle: *mut c_void,
    view: Retained<PlatformView>,
    _ctx: Box<SendCtx>,
}

impl Player {
    fn new(kind: PlayerBackend, ctx: ComponentContext) -> Self {
        let ctx = Box::new(SendCtx(ctx));
        let ctx_ptr = (&*ctx as *const SendCtx) as *mut c_void;

        let handle =
            unsafe { dester_player_new(kind.as_cstr().as_ptr(), emit_trampoline, ctx_ptr) };

        assert!(
            !handle.is_null(),
            "dester_player_new: unknown kind {kind:?} — is the Obj-C backend built?"
        );

        let view_ptr = unsafe { dester_player_view(handle) };

        let view = match unsafe { Retained::retain(view_ptr as *mut PlatformView) } {
            Some(view) => view,
            None => {
                unsafe {
                    dester_player_free(handle);
                }

                panic!("dester_player_view returned null for kind {kind:?}");
            }
        };

        Self {
            handle,
            view,
            _ctx: ctx,
        }
    }

    fn set_prop_inner(&mut self, name: &str, value: Option<&JsonValue>) {
        let c_name = CString::new(name)
            .unwrap_or_else(|_| panic!("set_prop: name {name:?} contains a NUL byte"));

        let json_str = value.map_or_else(|| "null".to_owned(), |v| v.to_string());

        let c_json = CString::new(json_str)
            .expect("set_prop: serialized JSON unexpectedly contains a NUL byte");

        unsafe {
            dester_player_set_prop(self.handle, c_name.as_ptr(), c_json.as_ptr());
        }
    }

    fn command_inner(&mut self, name: &str, args: &JsonValue) {
        if name == "audioTrack" || name == "subtitleTrack" {
            println!("[TRACK][RUST] Command: {name} {args}");
        }

        let c_name = CString::new(name)
            .unwrap_or_else(|_| panic!("command: name {name:?} contains a NUL byte"));

        let c_json = CString::new(args.to_string())
            .expect("command: serialized JSON unexpectedly contains a NUL byte");

        unsafe {
            dester_player_command(self.handle, c_name.as_ptr(), c_json.as_ptr());
        }
    }
}

// iOS NativeComponent

#[cfg(target_os = "ios")]
impl NativeComponent for Player {
    fn view(&self) -> &UIView {
        &self.view
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        self.set_prop_inner(name, value);
    }

    fn command(&mut self, name: &str, args: &JsonValue) {
        self.command_inner(name, args);
    }
}

// macOS NativeComponent

#[cfg(target_os = "macos")]
impl NativeComponent for Player {
    fn view(&self) -> Retained<NSView> {
        self.view.clone()
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        self.set_prop_inner(name, value);
    }

    fn command(&mut self, name: &str, args: &JsonValue) {
        self.command_inner(name, args);
    }
}

// Cleanup

impl Drop for Player {
    fn drop(&mut self) {
        // Stop VLC and detach callbacks before releasing the context.
        unsafe {
            dester_player_free(self.handle);
        }
    }
}
