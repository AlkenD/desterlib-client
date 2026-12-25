use nsh_core::prelude::*;

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple;

#[cfg(target_os = "android")]
mod android;

#[cfg(target_os = "windows")]
mod windows_backend;

#[native_module("dester/native")]
fn native(_registry: &mut Registry) {}

#[cfg(target_os = "macos")]
#[native_components(macos)]
fn components(components: &nsh_platform_macos::Components) {
    apple::register(components);
}

#[cfg(target_os = "ios")]
#[native_components(ios)]
fn components(components: &nsh_platform_ios::Components) {
    apple::register(components);
}

#[cfg(target_os = "android")]
#[native_components(android)]
fn components(components: &nsh::Components) {
    android::register(components);
}

#[cfg(target_os = "windows")]
#[native_components(windows)]
fn components(components: &nsh_platform_windows::Components) {
    windows_backend::register(components);
}
