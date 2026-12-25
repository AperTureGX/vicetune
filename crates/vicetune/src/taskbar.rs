//! Windows taskbar integration:
//!
//! - previous, play/pause and next buttons in the window's taskbar preview;
//! - the recent playlists and albums in the jump list (right click on the
//!   taskbar icon), each starting ViceTune with `--play <uri>`, which a
//!   running ViceTune receives from the new launch;
//! - a quiet Windows notification with the cover and the song when a new
//!   song starts while ViceTune is in the background.
//!
//! Elsewhere these do nothing.

use super::*;

/// What the taskbar asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Toggle,
    Next,
    Previous,
    /// A playlist or album from the jump list.
    Play(String),
}

/// How many playlists and albums the jump list shows.
const RECENT: usize = 6;

/// A Spotify playlist or album URI, the only kind the jump list starts.
pub fn playable(uri: &str) -> bool {
    let Some(id) = uri
        .strip_prefix("spotify:playlist:")
        .or_else(|| uri.strip_prefix("spotify:album:"))
    else {
        return false;
    };
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The `--play <uri>` this launch was started with, from the jump list.
pub fn play_argument() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--play" {
            return args.next().filter(|uri| playable(uri));
        }
    }
    None
}

/// Puts `uri` first in `recent`, once, keeping the newest few.
fn remember(recent: &mut Vec<(String, String)>, uri: &str, title: &str) -> bool {
    if recent.first().is_some_and(|(u, t)| u == uri && t == title) {
        return false;
    }
    recent.retain(|(u, _)| u != uri);
    recent.insert(0, (uri.to_owned(), title.to_owned()));
    recent.truncate(RECENT);
    true
}

impl Desk {
    /// Keeps the taskbar in step with playback: the play/pause button, the
    /// jump list and the song notification. Runs every frame and, while the
    /// window is minimized, from the background update.
    pub fn taskbar_sync(&mut self, w: Option<&Window>) {
        let audio = self.audio.clone();
        imp::status(audio.is_playing(), audio.now_playing.is_some());
        if !self.v.jump_ready {
            self.v.jump_ready = true;
            imp::recent(&self.extra.jump_recent, tr("Recent playlists"));
        }
        if audio.context_uri != self.v.jumped {
            self.v.jumped = audio.context_uri.clone();
            let title = audio.context_label.trim();
            if playable(&audio.context_uri)
                && !title.is_empty()
                && remember(&mut self.extra.jump_recent, &audio.context_uri, title)
            {
                imp::recent(&self.extra.jump_recent, tr("Recent playlists"));
                self.save();
            }
        }
        let Some(track) = audio.now_playing.as_ref() else {
            return;
        };
        if track.uri == self.v.noticed || !audio.playing {
            return;
        }
        let first = self.v.noticed.is_empty();
        self.v.noticed = track.uri.clone();
        let focused = w.is_some_and(|w| w.has_focus() && w.is_minimized() != Some(true));
        if first || focused || self.extra.no_song_notice || track.narration.is_some() {
            return;
        }
        imp::notify(
            &track.title,
            &track.artist_names,
            track.art.pick(160).filter(|url| url.starts_with("https://")),
        );
    }
}

pub fn init(window: &Window) {
    imp::init(window)
}

/// The next button pressed in the taskbar or playlist picked in the jump list.
pub fn next() -> Option<Action> {
    imp::next()
}

/// Hands `uri` to a ViceTune that is already running; `false` if none is.
pub fn forward(uri: &str) -> bool {
    imp::forward(uri)
}

#[cfg(not(windows))]
mod imp {
    use super::Action;
    use rust_glass::winit::window::Window;

    pub fn init(_window: &Window) {}
    pub fn next() -> Option<Action> {
        None
    }
    pub fn status(_playing: bool, _track: bool) {}
    pub fn recent(_items: &[(String, String)], _category: &str) {}
    pub fn notify(_title: &str, _artist: &str, _art: Option<String>) {}
    pub fn forward(_uri: &str) -> bool {
        false
    }
}

#[cfg(windows)]
mod imp {
    use super::{Action, RECENT};
    use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use rust_glass::winit::window::Window;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU8, Ordering};
    use std::sync::Mutex;
    use vicetune_core::user_data;
    use windows::core::{Interface, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DefSubclassProc, DestinationList, EnumerableObjectCollection, ICustomDestinationList,
        IShellLinkW, ITaskbarList3, RemoveWindowSubclass, SHStrDupW, SetWindowSubclass, ShellLink,
        TaskbarList, THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, FindWindowW, GetSystemMetrics, IsIconic, RegisterWindowMessageW,
        SendMessageW, SetForegroundWindow, ShowWindow, HICON, LR_DEFAULTCOLOR, SM_CXSMICON,
        SW_RESTORE, SW_SHOW, WM_COMMAND, WM_COPYDATA, WM_NCDESTROY,
    };

    const SUBCLASS_ID: usize = 7;
    /// Marks a WM_COPYDATA from another ViceTune launch: "VTPL".
    const COPY_PLAY: usize = 0x5654_504c;
    const PREVIOUS: u32 = 1;
    const TOGGLE: u32 = 2;
    const NEXT: u32 = 3;
    /// Registered for toasts in HKCU\Software\Classes\AppUserModelId.
    const APP_ID: &str = "AperTureGX.ViceTune";

    static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
    static BUTTON_CREATED: AtomicU32 = AtomicU32::new(0);
    /// 0 unknown, 1 paused or stopped, 2 playing; with 4 added when no song is loaded.
    static SHOWN: AtomicU8 = AtomicU8::new(0);
    static QUEUE: Mutex<VecDeque<Action>> = Mutex::new(VecDeque::new());
    /// Newest jump list wanted, published by one worker at a time.
    static JUMP: Mutex<Option<(Vec<(String, String)>, String)>> = Mutex::new(None);
    static JUMP_BUSY: Mutex<bool> = Mutex::new(false);
    /// The newest song to notify about, shown by one worker at a time.
    static NOTICE: Mutex<Option<(String, String, Option<String>)>> = Mutex::new(None);
    static NOTICE_BUSY: Mutex<bool> = Mutex::new(false);

    struct Thumbs {
        list: ITaskbarList3,
        added: bool,
        icons: [HICON; 4],
    }

    thread_local! {
        static THUMBS: RefCell<Option<Thumbs>> = const { RefCell::new(None) };
    }

    fn hwnd() -> Option<HWND> {
        let raw = HWND_RAW.load(Ordering::Relaxed);
        (raw != 0).then(|| HWND(raw as *mut std::ffi::c_void))
    }

    fn push(action: Action) {
        if let Ok(mut queue) = QUEUE.lock() {
            if queue.len() < 16 {
                queue.push_back(action);
            }
        }
    }

    pub fn next() -> Option<Action> {
        QUEUE.lock().ok()?.pop_front()
    }

    pub fn init(window: &Window) {
        if HWND_RAW.load(Ordering::Relaxed) != 0 {
            return;
        }
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(raw) = handle.as_raw() else {
            return;
        };
        let hwnd = HWND(raw.hwnd.get() as _);
        HWND_RAW.store(hwnd.0 as isize, Ordering::Relaxed);
        // The taskbar's COM objects live on this, the window's, thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let name: Vec<u16> = "TaskbarButtonCreated\0".encode_utf16().collect();
        let message = unsafe { RegisterWindowMessageW(PCWSTR(name.as_ptr())) };
        BUTTON_CREATED.store(message, Ordering::Relaxed);
        unsafe {
            let _ = SetWindowSubclass(hwnd, Some(proc), SUBCLASS_ID, 0);
        }
        if let Some(uri) = super::play_argument() {
            push(Action::Play(uri));
        }
    }

    unsafe extern "system" fn proc(
        window: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        let created = BUTTON_CREATED.load(Ordering::Relaxed);
        if created != 0 && msg == created {
            SHOWN.store(0, Ordering::Relaxed);
            THUMBS.with(|t| {
                if let Some(t) = t.borrow_mut().as_mut() {
                    t.added = false;
                }
            });
        } else if msg == WM_COMMAND && (wp.0 >> 16) as u32 & 0xffff == THBN_CLICKED {
            match wp.0 as u32 & 0xffff {
                PREVIOUS => push(Action::Previous),
                TOGGLE => push(Action::Toggle),
                NEXT => push(Action::Next),
                _ => {}
            }
            return LRESULT(0);
        } else if msg == WM_COPYDATA && lp.0 != 0 {
            let data = &*(lp.0 as *const COPYDATASTRUCT);
            if data.dwData == COPY_PLAY && !data.lpData.is_null() && data.cbData <= 1024 {
                let units = std::slice::from_raw_parts(
                    data.lpData as *const u16,
                    data.cbData as usize / 2,
                );
                let uri = String::from_utf16_lossy(units);
                if super::playable(&uri) {
                    push(Action::Play(uri));
                    let _ = ShowWindow(window, SW_SHOW);
                    if IsIconic(window).as_bool() {
                        let _ = ShowWindow(window, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(window);
                }
                return LRESULT(1);
            }
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(window, Some(proc), id);
        }
        DefSubclassProc(window, msg, wp, lp)
    }

    /// Shows the play or the pause button as playback changes. The buttons
    /// are added once Windows has made the taskbar button.
    pub fn status(playing: bool, track: bool) {
        let Some(window) = hwnd() else { return };
        let state = if playing { 2 } else { 1 } + if track { 0 } else { 4 };
        if SHOWN.load(Ordering::Relaxed) == state {
            return;
        }
        THUMBS.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_none() {
                let list: windows::core::Result<ITaskbarList3> =
                    unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) };
                let Ok(list) = list else {
                    return;
                };
                if unsafe { list.HrInit() }.is_err() {
                    return;
                }
                *slot = Some(Thumbs {
                    list,
                    added: false,
                    icons: icons(),
                });
            }
            let Some(thumbs) = slot.as_mut() else { return };
            let buttons = [
                button(PREVIOUS, thumbs.icons[0], crate::i18n::tr("Previous")),
                if playing {
                    button(TOGGLE, thumbs.icons[2], crate::i18n::tr("Pause"))
                } else {
                    button(TOGGLE, thumbs.icons[1], crate::i18n::tr("Play"))
                },
                button(NEXT, thumbs.icons[3], crate::i18n::tr("Next")),
            ];
            let done = unsafe {
                if thumbs.added {
                    thumbs.list.ThumbBarUpdateButtons(window, &buttons)
                } else {
                    thumbs.list.ThumbBarAddButtons(window, &buttons)
                }
            };
            if done.is_ok() {
                thumbs.added = true;
                SHOWN.store(state, Ordering::Relaxed);
            }
        });
    }

    fn button(id: u32, icon: HICON, tip: &str) -> THUMBBUTTON {
        let mut b = THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            hIcon: icon,
            dwFlags: THBF_ENABLED,
            ..Default::default()
        };
        for (slot, unit) in b.szTip.iter_mut().zip(tip.encode_utf16().take(259)) {
            *slot = unit;
        }
        b
    }

    /// Previous, play, pause and next, white on transparent, drawn at the
    /// size of a small icon.
    fn icons() -> [HICON; 4] {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
        [Glyph::Previous, Glyph::Play, Glyph::Pause, Glyph::Next].map(|glyph| {
            let png = draw(glyph, size);
            unsafe {
                CreateIconFromResourceEx(&png, true, 0x0003_0000, size as i32, size as i32, LR_DEFAULTCOLOR)
            }
            .unwrap_or_default()
        })
    }

    #[derive(Clone, Copy)]
    enum Glyph {
        Previous,
        Play,
        Pause,
        Next,
    }

    /// Whether the point (in units of the icon, 0 to 1) is inside the glyph.
    fn inside(glyph: Glyph, x: f32, y: f32) -> bool {
        let triangle = |ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32| {
            let s = |px: f32, py: f32, qx: f32, qy: f32, rx: f32, ry: f32| {
                (px - rx) * (qy - ry) - (qx - rx) * (py - ry)
            };
            let d1 = s(x, y, ax, ay, bx, by);
            let d2 = s(x, y, bx, by, cx, cy);
            let d3 = s(x, y, cx, cy, ax, ay);
            !((d1 < 0. || d2 < 0. || d3 < 0.) && (d1 > 0. || d2 > 0. || d3 > 0.))
        };
        let bar = |left: f32, right: f32| x >= left && x <= right && (0.22..=0.78).contains(&y);
        match glyph {
            Glyph::Play => triangle(0.28, 0.18, 0.28, 0.82, 0.84, 0.5),
            Glyph::Pause => bar(0.24, 0.42) || bar(0.58, 0.76),
            Glyph::Next => triangle(0.18, 0.22, 0.18, 0.78, 0.66, 0.5) || bar(0.68, 0.8),
            Glyph::Previous => triangle(0.82, 0.22, 0.82, 0.78, 0.34, 0.5) || bar(0.2, 0.32),
        }
    }

    /// A PNG of the glyph, antialiased by sampling each pixel 16 times.
    fn draw(glyph: Glyph, size: u32) -> Vec<u8> {
        use image::ImageEncoder;
        let mut rgba = Vec::with_capacity((size * size * 4) as usize);
        for py in 0..size {
            for px in 0..size {
                let mut hits = 0u32;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let x = (px as f32 + (sx as f32 + 0.5) / 4.) / size as f32;
                        let y = (py as f32 + (sy as f32 + 0.5) / 4.) / size as f32;
                        hits += inside(glyph, x, y) as u32;
                    }
                }
                rgba.extend_from_slice(&[255, 255, 255, (hits * 255 / 16) as u8]);
            }
        }
        let mut png = Vec::new();
        let _ = image::codecs::png::PngEncoder::new(&mut png).write_image(
            &rgba,
            size,
            size,
            image::ExtendedColorType::Rgba8,
        );
        png
    }

    pub fn forward(uri: &str) -> bool {
        let title = HSTRING::from("ViceTune");
        let Ok(window) = (unsafe { FindWindowW(PCWSTR::null(), &title) }) else {
            return false;
        };
        if window.0.is_null() {
            return false;
        }
        let units: Vec<u16> = uri.encode_utf16().collect();
        let data = COPYDATASTRUCT {
            dwData: COPY_PLAY,
            cbData: (units.len() * 2) as u32,
            lpData: units.as_ptr() as *mut std::ffi::c_void,
        };
        let answer = unsafe {
            SendMessageW(
                window,
                WM_COPYDATA,
                Some(WPARAM(0)),
                Some(LPARAM(&data as *const COPYDATASTRUCT as isize)),
            )
        };
        answer.0 == 1
    }

    /// Publishes the jump list on a worker thread; only the newest list
    /// wanted is written.
    pub fn recent(items: &[(String, String)], category: &str) {
        if let Ok(mut wanted) = JUMP.lock() {
            *wanted = Some((items.to_vec(), category.to_owned()));
        }
        let Ok(mut busy) = JUMP_BUSY.lock() else { return };
        if *busy {
            return;
        }
        *busy = true;
        drop(busy);
        std::thread::spawn(|| {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            loop {
                let next = JUMP.lock().ok().and_then(|mut w| w.take());
                let Some((items, category)) = next else {
                    if let Ok(mut busy) = JUMP_BUSY.lock() {
                        *busy = false;
                    }
                    break;
                };
                if let Err(error) = publish(&items, &category) {
                    eprintln!("jump list: {error}");
                }
            }
        });
    }

    fn text_value(text: &str) -> windows::core::Result<PROPVARIANT> {
        let owned = unsafe { SHStrDupW(&HSTRING::from(text))? };
        Ok(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_LPWSTR,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 { pwszVal: owned },
                }),
            },
        })
    }

    fn publish(items: &[(String, String)], category: &str) -> windows::core::Result<()> {
        let exe = std::env::current_exe().map_err(|_| windows::core::Error::from_win32())?;
        let exe = HSTRING::from(exe.as_os_str());
        unsafe {
            let list: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
            let mut slots = 0u32;
            let removed: IObjectArray = list.BeginList(&mut slots)?;
            // Playlists the person removed from the list stay off it.
            let mut gone = Vec::new();
            for i in 0..removed.GetCount().unwrap_or(0) {
                if let Ok(link) = removed.GetAt::<IShellLinkW>(i) {
                    let mut args = [0u16; 512];
                    if link.GetArguments(&mut args).is_ok() {
                        let end = args.iter().position(|&c| c == 0).unwrap_or(args.len());
                        gone.push(String::from_utf16_lossy(&args[..end]));
                    }
                }
            }
            let collection: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            let mut count = 0;
            for (uri, title) in items.iter().take(RECENT.min(slots.max(1) as usize)) {
                let arguments = format!("--play {uri}");
                if gone.contains(&arguments) {
                    continue;
                }
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&exe)?;
                link.SetArguments(&HSTRING::from(arguments))?;
                link.SetIconLocation(&exe, 0)?;
                link.SetDescription(&HSTRING::from(title.as_str()))?;
                let store: IPropertyStore = link.cast()?;
                store.SetValue(&PKEY_Title, &text_value(title)?)?;
                store.Commit()?;
                collection.AddObject(&link)?;
                count += 1;
            }
            if count > 0 {
                let array: IObjectArray = collection.cast()?;
                list.AppendCategory(&HSTRING::from(category), &array)?;
            }
            list.CommitList()
        }
    }

    /// Shows the notification on a worker thread, after fetching the cover.
    pub fn notify(title: &str, artist: &str, art: Option<String>) {
        if let Ok(mut wanted) = NOTICE.lock() {
            *wanted = Some((title.to_owned(), artist.to_owned(), art));
        }
        let Ok(mut busy) = NOTICE_BUSY.lock() else { return };
        if *busy {
            return;
        }
        *busy = true;
        drop(busy);
        std::thread::spawn(|| {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            loop {
                let next = NOTICE.lock().ok().and_then(|mut w| w.take());
                let Some((title, artist, art)) = next else {
                    if let Ok(mut busy) = NOTICE_BUSY.lock() {
                        *busy = false;
                    }
                    break;
                };
                let cover = art.and_then(|url| fetch_cover(&url));
                if let Err(error) = toast(&title, &artist, cover.as_deref()) {
                    eprintln!("song notification: {error}");
                }
            }
        });
    }

    /// The folder for notification pictures.
    fn notice_dir() -> std::path::PathBuf {
        user_data::data_dir().join("notifications")
    }

    /// Downloads the cover once into its own file: Windows keeps pictures by
    /// file name, so each cover gets a name of its own. Only the newest few
    /// are kept.
    fn fetch_cover(url: &str) -> Option<std::path::PathBuf> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        url.hash(&mut hasher);
        let dir = notice_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("cover-{:016x}.jpg", hasher.finish()));
        if !path.is_file() {
            let bytes = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(8))
                .build()
                .ok()?
                .get(url)
                .send()
                .ok()?
                .error_for_status()
                .ok()?
                .bytes()
                .ok()?;
            if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 {
                return None;
            }
            std::fs::write(&path, &bytes).ok()?;
            prune(&dir);
        }
        Some(path)
    }

    fn prune(dir: &std::path::Path) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut covers: Vec<_> = entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("cover-"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        covers.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in covers.into_iter().skip(8) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Registers ViceTune for notifications once: Windows shows them only
    /// for a known app id, with its name and icon.
    fn register() -> Option<()> {
        static DONE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        DONE.get_or_init(|| {
            let dir = notice_dir();
            let icon = dir.join("vicetune.png");
            let wrote = std::fs::create_dir_all(&dir).is_ok()
                && std::fs::write(&icon, include_bytes!("../../../assets/vicetune_icon_64.png")).is_ok();
            let key = windows_registry::CURRENT_USER
                .create(format!(r"Software\Classes\AppUserModelId\{APP_ID}"));
            match key {
                Ok(key) => {
                    let _ = key.set_string("DisplayName", "ViceTune");
                    if wrote {
                        let _ = key.set_string("IconUri", icon.to_string_lossy().as_ref());
                    }
                    true
                }
                Err(_) => false,
            }
        })
        .then_some(())
    }

    fn escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }

    fn file_url(path: &std::path::Path) -> String {
        let path = path.to_string_lossy().replace('\\', "/");
        let mut url = String::from("file:///");
        for c in path.chars() {
            match c {
                ' ' => url.push_str("%20"),
                '#' => url.push_str("%23"),
                '%' => url.push_str("%25"),
                c => url.push(c),
            }
        }
        url
    }

    fn toast(title: &str, artist: &str, cover: Option<&std::path::Path>) -> windows::core::Result<()> {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        if register().is_none() {
            return Ok(());
        }
        let image = cover
            .map(|path| {
                format!(
                    r#"<image placement="appLogoOverride" src="{}"/>"#,
                    escape(&file_url(path))
                )
            })
            .unwrap_or_default();
        let artist = if artist.trim().is_empty() {
            String::new()
        } else {
            format!("<text>{}</text>", escape(artist))
        };
        let xml = format!(
            r#"<toast duration="short"><visual><binding template="ToastGeneric">{image}<text>{}</text>{artist}</binding></visual><audio silent="true"/></toast>"#,
            escape(title)
        );
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(xml))?;
        let notification = ToastNotification::CreateToastNotification(&document)?;
        // One notification at a time: each new song replaces the last.
        notification.SetTag(&HSTRING::from("now-playing"))?;
        notification.SetGroup(&HSTRING::from("ViceTune"))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&notification)
    }
}
