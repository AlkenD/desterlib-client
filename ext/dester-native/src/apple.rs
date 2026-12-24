use std::ffi::{CStr, CString, c_char, c_void};
use std::rc::Rc;

use objc2::rc::Retained;
use serde_json::Value as JsonValue;

#[cfg(target_os = "ios")]
use nsh_platform_ios::{ComponentContext, Components, NativeComponent};
#[cfg(target_os = "macos")]
use nsh_platform_macos::{ComponentContext, Components, NativeComponent};

#[cfg(target_os = "ios")]
type PlatformView = objc2_ui_kit::UIView;
#[cfg(target_os = "macos")]
type PlatformView = objc2_app_kit::NSView;

type EmitFn = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);

unsafe extern "C" {
    fn dester_player_new(kind: *const c_char, emit: EmitFn, user: *mut c_void) -> *mut c_void;
    fn dester_player_view(handle: *mut c_void) -> *mut c_void;
    fn dester_player_set_prop(handle: *mut c_void, name: *const c_char, json: *const c_char);
    fn dester_player_command(handle: *mut c_void, name: *const c_char, json: *const c_char);
    fn dester_player_free(handle: *mut c_void);
}

pub fn register(components: &Components) {
    components.register(
        "dester.player.vlc",
        Rc::new(|ctx: ComponentContext| -> Box<dyn NativeComponent> { Box::new(Player::new(ctx)) }),
    );
}

unsafe extern "C" fn emit_trampoline(user: *mut c_void, name: *const c_char, json: *const c_char) {
    if user.is_null() || name.is_null() || json.is_null() {
        return;
    }
    let ctx = unsafe { &*(user as *const ComponentContext) };
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    let json = unsafe { CStr::from_ptr(json) }.to_string_lossy();
    let value = serde_json::from_str(&json).unwrap_or(JsonValue::Null);

    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ctx.emit(&name, value);
    }));
}

struct Player {
    handle: *mut c_void,
    view: Retained<PlatformView>,
    _ctx: Box<ComponentContext>,
}

impl Player {
    fn new(ctx: ComponentContext) -> Self {
        let ctx = Box::new(ctx);
        let ctx_ptr = (&*ctx as *const ComponentContext) as *mut c_void;

        let handle = unsafe { dester_player_new(c"vlc".as_ptr(), emit_trampoline, ctx_ptr) };
        assert!(!handle.is_null(), "dester_player_new failed");

        let view_ptr = unsafe { dester_player_view(handle) };
        let view = unsafe { Retained::retain(view_ptr as *mut PlatformView) }
            .expect("dester_player_view returned null");

        Self {
            handle,
            view,
            _ctx: ctx,
        }
    }

    fn send(
        &mut self,
        f: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
        name: &str,
        json: String,
    ) {
        let (Ok(name), Ok(json)) = (CString::new(name), CString::new(json)) else {
            return;
        };
        unsafe { f(self.handle, name.as_ptr(), json.as_ptr()) }
    }
}

impl NativeComponent for Player {
    #[cfg(target_os = "ios")]
    fn view(&self) -> &PlatformView {
        &self.view
    }

    #[cfg(target_os = "macos")]
    fn view(&self) -> Retained<PlatformView> {
        self.view.clone()
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        let json = value.map_or_else(|| "null".to_owned(), JsonValue::to_string);
        self.send(dester_player_set_prop, name, json);
    }

    fn command(&mut self, name: &str, args: &JsonValue) {
        self.send(dester_player_command, name, args.to_string());
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Detach callbacks before the context is released.
        unsafe { dester_player_free(self.handle) }
    }
}
