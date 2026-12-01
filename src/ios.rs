//! What ViceTune needs from iOS itself: an audio session that keeps music
//! playing with the screen locked or another app open, and the screen's
//! safe area (the notch, the Dynamic Island, the home indicator).

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send};

#[link(name = "AVFAudio", kind = "framework")]
unsafe extern "C" {
    static AVAudioSessionCategoryPlayback: &'static AnyObject;
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {}

/// Asks iOS for a playback session: music goes on in the background and
/// ignores the silent switch, like any music app.
pub fn start_audio_session() {
    // SAFETY: AVAudioSession's shared instance and its documented
    // setCategory:error: and setActive:error: selectors; a null error
    // pointer is allowed.
    unsafe {
        let session: Option<Retained<AnyObject>> = msg_send![class!(AVAudioSession), sharedInstance];
        let Some(session) = session else {
            log::warn!("no audio session");
            return;
        };
        let error: *mut *mut AnyObject = std::ptr::null_mut();
        let category: Bool = msg_send![&*session, setCategory: AVAudioSessionCategoryPlayback, error: error];
        let active: Bool = msg_send![&*session, setActive: Bool::YES, error: error];
        if !category.as_bool() || !active.as_bool() {
            log::warn!("the audio session did not start (category {}, active {})", category.as_bool(), active.as_bool());
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct UIEdgeInsets {
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
}

// SAFETY: matches UIEdgeInsets, four CGFloats (doubles on 64-bit iOS).
unsafe impl Encode for UIEdgeInsets {
    const ENCODING: Encoding = Encoding::Struct("UIEdgeInsets", &[f64::ENCODING, f64::ENCODING, f64::ENCODING, f64::ENCODING]);
}

/// The screen's edges the app should keep clear of, in points.
#[derive(Clone, Copy, Debug, Default)]
pub struct SafeArea {
    pub top: f32,
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
}

/// The key window's safe area, or none before there is a window.
pub fn safe_area() -> SafeArea {
    // SAFETY: UIApplication's shared application, its windows array and a
    // window's safeAreaInsets, all read on the main thread (eframe draws
    // there).
    unsafe {
        let Some(class) = AnyClass::get(c"UIApplication") else {
            return SafeArea::default();
        };
        let app: Option<Retained<AnyObject>> = msg_send![class, sharedApplication];
        let Some(app) = app else {
            return SafeArea::default();
        };
        let windows: Option<Retained<AnyObject>> = msg_send![&*app, windows];
        let Some(windows) = windows else {
            return SafeArea::default();
        };
        let window: Option<Retained<AnyObject>> = msg_send![&*windows, firstObject];
        let Some(window) = window else {
            return SafeArea::default();
        };
        let insets: UIEdgeInsets = msg_send![&*window, safeAreaInsets];
        SafeArea {
            top: insets.top as f32,
            left: insets.left as f32,
            bottom: insets.bottom as f32,
            right: insets.right as f32,
        }
    }
}
