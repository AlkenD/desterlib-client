use std::ffi::c_void;
use std::rc::Rc;

use nsh::jni::{
    JNIEnv, NativeMethod,
    errors::Result as JniResult,
    objects::{GlobalRef, JClass, JObject, JString, JValue},
    sys::jlong,
};
use nsh::{ComponentContext, Components, NativeComponent};
use serde_json::Value as JsonValue;

const CLASS: &str = "com.dester.player.VlcPlayer";

pub fn register(components: &Components) {
    components.register(
        "dester.player.vlc",
        Rc::new(|ctx: ComponentContext| -> Box<dyn NativeComponent> {
            Box::new(Player::new(ctx).expect("cannot create VlcPlayer"))
        }),
    );
}

/// Java -> Rust events.
extern "system" fn native_emit(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    ctx: jlong,
    name: JString<'_>,
    json: JString<'_>,
) {
    if ctx == 0 {
        return;
    }
    let Ok(name) = env.get_string(&name).map(String::from) else {
        return;
    };
    let Ok(json) = env.get_string(&json).map(String::from) else {
        return;
    };
    let ctx = unsafe { &*(ctx as *const ComponentContext) };
    ctx.emit(
        &name,
        serde_json::from_str(&json).unwrap_or(JsonValue::Null),
    );
}

struct Player {
    ctx: *mut ComponentContext,
    player: GlobalRef,
    view: GlobalRef,
}

impl Player {
    fn new(context: ComponentContext) -> JniResult<Self> {
        let ctx = Box::into_raw(Box::new(context));
        let context = unsafe { &*ctx };

        let (player, view) = context.with_env(|env| {
            // Use the app's class loader so our own class is found.
            let android = context.android_context().as_obj();
            let loader = env
                .call_method(android, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
                .l()?;
            let class_name = env.new_string(CLASS)?;
            let class: JClass = env
                .call_method(
                    &loader,
                    "loadClass",
                    "(Ljava/lang/String;)Ljava/lang/Class;",
                    &[JValue::Object(&class_name)],
                )?
                .l()?
                .into();

            env.register_native_methods(
                &class,
                &[NativeMethod {
                    name: "nativeEmit".into(),
                    sig: "(JLjava/lang/String;Ljava/lang/String;)V".into(),
                    fn_ptr: native_emit as *mut c_void,
                }],
            )?;

            let player: JObject = env.new_object(
                &class,
                "(Landroid/content/Context;J)V",
                &[JValue::Object(android), JValue::Long(ctx as jlong)],
            )?;
            let view = env
                .call_method(&player, "getView", "()Landroid/view/View;", &[])?
                .l()?;

            Ok((env.new_global_ref(&player)?, env.new_global_ref(&view)?))
        })?;

        Ok(Self { ctx, player, view })
    }

    fn send(&self, env: &mut JNIEnv<'_>, method: &str, name: &str, json: String) {
        let result = (|| -> JniResult<()> {
            let name = env.new_string(name)?;
            let json = env.new_string(json)?;
            env.call_method(
                self.player.as_obj(),
                method,
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&name), JValue::Object(&json)],
            )?;
            Ok(())
        })();

        if result.is_err() {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
    }
}

impl NativeComponent for Player {
    fn view(&self) -> &GlobalRef {
        &self.view
    }

    fn set_prop(&mut self, env: &mut JNIEnv<'_>, name: &str, value: Option<&JsonValue>) {
        let json = value.map_or_else(|| "null".to_owned(), JsonValue::to_string);
        self.send(env, "setProp", name, json);
    }

    fn command(&mut self, env: &mut JNIEnv<'_>, name: &str, args: &JsonValue) {
        self.send(env, "command", name, args.to_string());
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let context = unsafe { &*self.ctx };
        let _ = context.with_env(|env| {
            env.call_method(self.player.as_obj(), "destroy", "()V", &[])?;
            Ok(())
        });
        // Java has cleared its handle, so the context can go.
        unsafe { drop(Box::from_raw(self.ctx)) }
    }
}
