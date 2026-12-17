mod config;
#[cfg(target_os = "android")]
mod android_app;

#[cfg(target_os = "android")]
pub use android_app::android_main;
