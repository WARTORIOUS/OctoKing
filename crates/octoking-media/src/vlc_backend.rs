use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::path::{Path, PathBuf};

use libloading::Library;

use crate::analyzer::{spawn_track_analysis, AudioVisFrame, PrecomputedTrackAnalysis};
use crate::backend::{
    AspectRatio, EqSettings, MediaBackend, MediaMetaInfo, PlaybackSnapshot, TrackInfo, VideoFrame,
};

#[repr(C)]
pub(crate) struct LibVlcTrackDescription {
    id: c_int,
    name: *mut c_char,
    next: *mut LibVlcTrackDescription,
}

type FnGetVersion = unsafe extern "C" fn() -> *const c_char;
type FnNew = unsafe extern "C" fn(c_int, *const *const c_char) -> *mut c_void;
type FnRelease = unsafe extern "C" fn(*mut c_void);
type FnMediaNewPath = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
type FnMediaNewLoc = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
type FnMediaGetMeta = unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_char;
type FnMediaParse = unsafe extern "C" fn(*mut c_void);
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnPlayerNew = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type FnPlayerSetMedia = unsafe extern "C" fn(*mut c_void, *mut c_void);
type FnPlayerPlay = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnPlayerSetPause = unsafe extern "C" fn(*mut c_void, c_int);
type FnPlayerStop = unsafe extern "C" fn(*mut c_void);
type FnPlayerGetState = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnPlayerGetTime = unsafe extern "C" fn(*mut c_void) -> i64;
type FnPlayerSetTime = unsafe extern "C" fn(*mut c_void, i64);
type FnPlayerSetRate = unsafe extern "C" fn(*mut c_void, f32) -> c_int;
type FnAudioSetVol = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnAudioGetVol = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnAudioSetMute = unsafe extern "C" fn(*mut c_void, c_int);
type FnAudioGetMute = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnTrackDesc = unsafe extern "C" fn(*mut c_void) -> *mut LibVlcTrackDescription;
type FnTrackGet = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnTrackSet = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnTrackDescRelease = unsafe extern "C" fn(*mut LibVlcTrackDescription);
type FnAddSlave =
    unsafe extern "C" fn(*mut c_void, c_int, *const c_char, c_int) -> c_int;
type FnVideoSetAspect = unsafe extern "C" fn(*mut c_void, *const c_char);
type FnVideoGetSize =
    unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint, *mut c_uint) -> c_int;
type FnEqNew = unsafe extern "C" fn() -> *mut c_void;
type FnEqSetVal = unsafe extern "C" fn(*mut c_void, f32) -> c_int;
type FnEqSetBand = unsafe extern "C" fn(*mut c_void, f32, c_uint) -> c_int;
type FnPlayerSetEq = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;

type VideoLockCb =
    unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> *mut c_void;
type VideoUnlockCb =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *const *mut c_void);
type VideoDisplayCb = unsafe extern "C" fn(*mut c_void, *mut c_void);
type VideoFormatCb = unsafe extern "C" fn(
    *mut *mut c_void,
    *mut c_char,
    *mut c_uint,
    *mut c_uint,
    *mut c_uint,
    *mut c_uint,
) -> c_uint;
type VideoCleanupCb = unsafe extern "C" fn(*mut c_void);

type FnVideoSetCallbacks = unsafe extern "C" fn(
    *mut c_void,
    Option<VideoLockCb>,
    Option<VideoUnlockCb>,
    Option<VideoDisplayCb>,
    *mut c_void,
);
type FnVideoSetFormatCallbacks =
    unsafe extern "C" fn(*mut c_void, Option<VideoFormatCb>, Option<VideoCleanupCb>);

pub(crate) struct VlcApi {
    _core_lib: Option<Library>,
    pub(crate) lib: Library,
    pub(crate) get_version: FnGetVersion,
    pub(crate) new: FnNew,
    pub(crate) release: FnRelease,
    pub(crate) media_new_path: FnMediaNewPath,
    pub(crate) media_new_location: FnMediaNewLoc,
    pub(crate) media_release: FnRelease,
    pub(crate) media_get_meta: Option<FnMediaGetMeta>,
    pub(crate) media_parse: Option<FnMediaParse>,
    pub(crate) vlc_free: Option<FnFree>,
    pub(crate) player_new: FnPlayerNew,
    pub(crate) player_release: FnRelease,
    pub(crate) player_set_media: FnPlayerSetMedia,
    pub(crate) player_play: FnPlayerPlay,
    pub(crate) player_set_pause: FnPlayerSetPause,
    pub(crate) player_stop: FnPlayerStop,
    pub(crate) player_get_state: FnPlayerGetState,
    pub(crate) player_get_time: FnPlayerGetTime,
    pub(crate) player_set_time: FnPlayerSetTime,
    pub(crate) player_get_length: FnPlayerGetTime,
    pub(crate) player_set_rate: FnPlayerSetRate,
    pub(crate) audio_set_volume: FnAudioSetVol,
    pub(crate) audio_get_volume: Option<FnAudioGetVol>,
    pub(crate) audio_set_mute: FnAudioSetMute,
    pub(crate) audio_get_mute: Option<FnAudioGetMute>,
    pub(crate) audio_get_track_description: Option<FnTrackDesc>,
    pub(crate) audio_get_track: Option<FnTrackGet>,
    pub(crate) audio_set_track: Option<FnTrackSet>,
    pub(crate) video_get_spu_description: Option<FnTrackDesc>,
    pub(crate) video_get_spu: Option<FnTrackGet>,
    pub(crate) video_set_spu: Option<FnTrackSet>,
    pub(crate) track_description_list_release: Option<FnTrackDescRelease>,
    pub(crate) add_slave: Option<FnAddSlave>,
    pub(crate) video_set_aspect_ratio: Option<FnVideoSetAspect>,
    pub(crate) video_get_size: Option<FnVideoGetSize>,
    pub(crate) video_set_callbacks: Option<FnVideoSetCallbacks>,
    pub(crate) video_set_format_callbacks: Option<FnVideoSetFormatCallbacks>,
    pub(crate) eq_new: Option<FnEqNew>,
    pub(crate) eq_release: Option<FnRelease>,
    pub(crate) eq_set_preamp: Option<FnEqSetVal>,
    pub(crate) eq_set_amp_at_index: Option<FnEqSetBand>,
    pub(crate) player_set_equalizer: Option<FnPlayerSetEq>,
}

// SAFETY: Access is serialized inside `LibVlcBackend` (not shared concurrently across threads).
unsafe impl Send for VlcApi {}

unsafe fn req_sym<T: Copy>(lib: &Library, name: &[u8]) -> Result<T, String> {
    lib.get::<T>(name)
        .map(|s| *s)
        .map_err(|e| format!("Missing libVLC symbol {:?}: {e}", String::from_utf8_lossy(name)))
}

unsafe fn opt_sym<T: Copy>(lib: &Library, name: &[u8]) -> Option<T> {
    lib.get::<T>(name).ok().map(|s| *s)
}

/// Discovers a directory containing `libvlc` without loading anything eagerly.
pub fn discover_vlc_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("media_engine").join("vlc"));
            candidates.push(dir.join("vlc"));
        }
    }
    if let Some(env_dir) = std::env::var_os("OCTOKING_VLC_DIR") {
        candidates.push(PathBuf::from(env_dir));
    }

    #[cfg(target_os = "windows")]
    {
        candidates.push(PathBuf::from(r"C:\Program Files\VideoLAN\VLC"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\VideoLAN\VLC"));
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/VLC.app/Contents/MacOS/lib"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/lib/x86_64-linux-gnu"));
        candidates.push(PathBuf::from("/usr/lib"));
        candidates.push(PathBuf::from("/usr/local/lib"));
    }

    candidates.into_iter().find(|dir| dir.join(vlc_lib_name()).is_file())
}

fn vlc_lib_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "libvlc.dll"
    }
    #[cfg(target_os = "macos")]
    {
        "libvlc.dylib"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "libvlc.so"
    }
}

fn vlc_core_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "libvlccore.dll"
    }
    #[cfg(target_os = "macos")]
    {
        "libvlccore.dylib"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "libvlccore.so"
    }
}

impl VlcApi {
    pub(crate) fn load_from_dir(dir: &Path) -> Result<Self, String> {
        let plugins = dir.join("plugins");
        if plugins.is_dir() && std::env::var_os("VLC_PLUGIN_PATH").is_none() {
            std::env::set_var("VLC_PLUGIN_PATH", &plugins);
        }

        let core_path = dir.join(vlc_core_name());
        let core_lib = if core_path.is_file() {
            unsafe { Library::new(&core_path).ok() }
        } else {
            None
        };

        let vlc_path = dir.join(vlc_lib_name());
        let lib = unsafe {
            Library::new(&vlc_path)
                .map_err(|e| format!("Failed to load {}: {e}", vlc_path.display()))?
        };

        unsafe {
            Ok(Self {
                get_version: req_sym(&lib, b"libvlc_get_version\0")?,
                new: req_sym(&lib, b"libvlc_new\0")?,
                release: req_sym(&lib, b"libvlc_release\0")?,
                media_new_path: req_sym(&lib, b"libvlc_media_new_path\0")?,
                media_new_location: req_sym(&lib, b"libvlc_media_new_location\0")?,
                media_release: req_sym(&lib, b"libvlc_media_release\0")?,
                media_get_meta: opt_sym(&lib, b"libvlc_media_get_meta\0"),
                media_parse: opt_sym(&lib, b"libvlc_media_parse\0"),
                vlc_free: opt_sym(&lib, b"libvlc_free\0"),
                player_new: req_sym(&lib, b"libvlc_media_player_new\0")?,
                player_release: req_sym(&lib, b"libvlc_media_player_release\0")?,
                player_set_media: req_sym(&lib, b"libvlc_media_player_set_media\0")?,
                player_play: req_sym(&lib, b"libvlc_media_player_play\0")?,
                player_set_pause: req_sym(&lib, b"libvlc_media_player_set_pause\0")?,
                player_stop: req_sym(&lib, b"libvlc_media_player_stop\0")?,
                player_get_state: req_sym(&lib, b"libvlc_media_player_get_state\0")?,
                player_get_time: req_sym(&lib, b"libvlc_media_player_get_time\0")?,
                player_set_time: req_sym(&lib, b"libvlc_media_player_set_time\0")?,
                player_get_length: req_sym(&lib, b"libvlc_media_player_get_length\0")?,
                player_set_rate: req_sym(&lib, b"libvlc_media_player_set_rate\0")?,
                audio_set_volume: req_sym(&lib, b"libvlc_audio_set_volume\0")?,
                audio_get_volume: opt_sym(&lib, b"libvlc_audio_get_volume\0"),
                audio_set_mute: req_sym(&lib, b"libvlc_audio_set_mute\0")?,
                audio_get_mute: opt_sym(&lib, b"libvlc_audio_get_mute\0"),
                audio_get_track_description: opt_sym(&lib, b"libvlc_audio_get_track_description\0"),
                audio_get_track: opt_sym(&lib, b"libvlc_audio_get_track\0"),
                audio_set_track: opt_sym(&lib, b"libvlc_audio_set_track\0"),
                video_get_spu_description: opt_sym(&lib, b"libvlc_video_get_spu_description\0"),
                video_get_spu: opt_sym(&lib, b"libvlc_video_get_spu\0"),
                video_set_spu: opt_sym(&lib, b"libvlc_video_set_spu\0"),
                track_description_list_release: opt_sym(
                    &lib,
                    b"libvlc_track_description_list_release\0",
                ),
                add_slave: opt_sym(&lib, b"libvlc_media_player_add_slave\0"),
                video_set_aspect_ratio: opt_sym(&lib, b"libvlc_video_set_aspect_ratio\0"),
                video_get_size: opt_sym(&lib, b"libvlc_video_get_size\0"),
                video_set_callbacks: opt_sym(&lib, b"libvlc_video_set_callbacks\0"),
                video_set_format_callbacks: opt_sym(&lib, b"libvlc_video_set_format_callbacks\0"),
                eq_new: opt_sym(&lib, b"libvlc_audio_equalizer_new\0"),
                eq_release: opt_sym(&lib, b"libvlc_audio_equalizer_release\0"),
                eq_set_preamp: opt_sym(&lib, b"libvlc_audio_equalizer_set_preamp\0"),
                eq_set_amp_at_index: opt_sym(&lib, b"libvlc_audio_equalizer_set_amp_at_index\0"),
                player_set_equalizer: opt_sym(&lib, b"libvlc_media_player_set_equalizer\0"),
                _core_lib: core_lib,
                lib,
            })
        }
    }

    pub(crate) fn version_string(&self) -> String {
        unsafe {
            let ptr = (self.get_version)();
            if ptr.is_null() {
                "unknown".to_string()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    pub(crate) fn create_instance(&self, extra_args: &[&str]) -> *mut c_void {
        let mut cstrings: Vec<CString> = Vec::with_capacity(4 + extra_args.len());
        for a in ["--no-video-title-show", "--quiet", "--no-stats", "--intf=dummy"] {
            if let Ok(cs) = CString::new(a) {
                cstrings.push(cs);
            }
        }
        for a in extra_args {
            if let Ok(cs) = CString::new(*a) {
                cstrings.push(cs);
            }
        }
        let ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        unsafe { (self.new)(ptrs.len() as c_int, ptrs.as_ptr()) }
    }
}

// Lock/display callback surface using an owned staging buffer and an atomic lock flag
// (never holds a MutexGuard across C callbacks).
mod safe_vbuf {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    pub struct CallbackSurface {
        pub width: u32,
        pub height: u32,
        pub pixels: Vec<u8>,
        pub locked: AtomicBool,
        pub ready: Mutex<Option<(u32, u32, Vec<u8>)>>,
    }

    impl CallbackSurface {
        pub fn new() -> Self {
            Self {
                width: 0,
                height: 0,
                pixels: Vec::new(),
                locked: AtomicBool::new(false),
                ready: Mutex::new(None),
            }
        }
    }

    pub unsafe extern "C" fn fmt_cb(
        opaque: *mut *mut c_void,
        chroma: *mut std::ffi::c_char,
        width: *mut std::ffi::c_uint,
        height: *mut std::ffi::c_uint,
        pitches: *mut std::ffi::c_uint,
        lines: *mut std::ffi::c_uint,
    ) -> std::ffi::c_uint {
        if opaque.is_null() || (*opaque).is_null() {
            return 0;
        }
        let surf = &mut *((*opaque) as *mut CallbackSurface);
        let w = (*width).max(1);
        let h = (*height).max(1);
        let c = std::slice::from_raw_parts_mut(chroma, 4);
        c[0] = b'B' as std::ffi::c_char;
        c[1] = b'G' as std::ffi::c_char;
        c[2] = b'R' as std::ffi::c_char;
        c[3] = b'A' as std::ffi::c_char;
        *pitches = w * 4;
        *lines = h;
        surf.width = w;
        surf.height = h;
        surf.pixels.resize((w * h * 4) as usize, 0);
        1
    }

    pub unsafe extern "C" fn cleanup_cb(_opaque: *mut c_void) {}

    pub unsafe extern "C" fn lock_cb(
        opaque: *mut c_void,
        planes: *mut *mut c_void,
    ) -> *mut c_void {
        let surf = &mut *(opaque as *mut CallbackSurface);
        surf.locked.store(true, Ordering::SeqCst);
        if surf.pixels.is_empty() {
            surf.pixels.resize(4, 0);
        }
        *planes = surf.pixels.as_mut_ptr() as *mut c_void;
        std::ptr::null_mut()
    }

    pub unsafe extern "C" fn unlock_cb(
        opaque: *mut c_void,
        _picture: *mut c_void,
        _planes: *const *mut c_void,
    ) {
        let surf = &mut *(opaque as *mut CallbackSurface);
        surf.locked.store(false, Ordering::SeqCst);
    }

    pub unsafe extern "C" fn display_cb(opaque: *mut c_void, _picture: *mut c_void) {
        let surf = &*(opaque as *const CallbackSurface);
        if surf.width == 0 || surf.height == 0 {
            return;
        }
        let mut rgba = Vec::with_capacity(surf.pixels.len());
        for px in surf.pixels.as_chunks::<4>().0 {
            rgba.push(px[2]);
            rgba.push(px[1]);
            rgba.push(px[0]);
            rgba.push(255);
        }
        if let Ok(mut guard) = surf.ready.lock() {
            *guard = Some((surf.width, surf.height, rgba));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VolumeSyncAction {
    NotReady,
    NeedsApply,
    Synced,
}

fn evaluate_volume_sync(
    actual_vol: i32,
    desired_vol: i32,
    actual_mute: Option<i32>,
    desired_mute: bool,
) -> VolumeSyncAction {
    if actual_vol < 0 {
        return VolumeSyncAction::NotReady;
    }
    if (actual_vol - desired_vol).abs() > 1 {
        return VolumeSyncAction::NeedsApply;
    }
    if actual_mute.is_some_and(|m| m >= 0 && (m != 0) != desired_mute) {
        return VolumeSyncAction::NeedsApply;
    }
    VolumeSyncAction::Synced
}

/// Lazy dynamic VideoLAN libVLC playback backend.
pub struct LibVlcBackend {
    api: VlcApi,
    vlc_dir: PathBuf,
    version: String,
    instance: *mut c_void,
    player: *mut c_void,
    current_media: *mut c_void,
    eq_ptr: *mut c_void,
    surface: Option<Box<safe_vbuf::CallbackSurface>>,
    meta: MediaMetaInfo,
    volume: f32,
    muted: bool,
    rate: f32,
    volume_sync_needed: bool,
    volume_sync_ticks: u8,
    spectrum_cache: [f32; 16],
    waveform_cache: [f32; 64],
    band_energy_cache: (f32, f32, f32),
    analysis: Option<PrecomputedTrackAnalysis>,
    meta_refreshed: bool,
}

unsafe impl Send for LibVlcBackend {}

impl LibVlcBackend {
    /// Discovers and initializes libVLC cleanly. Fails cleanly if libVLC isn't available.
    pub fn try_open() -> Result<Self, String> {
        let dir = discover_vlc_dir().ok_or_else(|| {
            "VideoLAN libVLC was not found in media_engine/vlc or system paths".to_string()
        })?;
        Self::from_dir(&dir)
    }

    pub fn from_dir(dir: &Path) -> Result<Self, String> {
        let api = VlcApi::load_from_dir(dir)?;
        let version = api.version_string();
        let instance = api.create_instance(&[]);
        if instance.is_null() {
            return Err("libvlc_new failed to initialize".to_string());
        }
        let player = unsafe { (api.player_new)(instance) };
        if player.is_null() {
            unsafe { (api.release)(instance) };
            return Err("libvlc_media_player_new failed".to_string());
        }

        let surface = Box::new(safe_vbuf::CallbackSurface::new());
        if let (Some(set_cb), Some(set_fmt)) =
            (api.video_set_callbacks, api.video_set_format_callbacks)
        {
            let ptr = &*surface as *const safe_vbuf::CallbackSurface as *mut c_void;
            unsafe {
                set_cb(
                    player,
                    Some(safe_vbuf::lock_cb),
                    Some(safe_vbuf::unlock_cb),
                    Some(safe_vbuf::display_cb),
                    ptr,
                );
                set_fmt(player, Some(safe_vbuf::fmt_cb), Some(safe_vbuf::cleanup_cb));
            }
        }

        Ok(Self {
            api,
            vlc_dir: dir.to_path_buf(),
            version,
            instance,
            player,
            current_media: std::ptr::null_mut(),
            eq_ptr: std::ptr::null_mut(),
            surface: Some(surface),
            meta: MediaMetaInfo::default(),
            volume: 1.0,
            muted: false,
            rate: 1.0,
            volume_sync_needed: true,
            volume_sync_ticks: 20,
            spectrum_cache: [0.0; 16],
            waveform_cache: [0.0; 64],
            band_energy_cache: (0.0, 0.0, 0.0),
            analysis: None,
            meta_refreshed: false,
        })
    }

    fn read_media_meta(&self, meta_idx: c_int) -> String {
        if self.current_media.is_null() {
            return String::new();
        }
        let Some(get_meta) = self.api.media_get_meta else {
            return String::new();
        };
        unsafe {
            let p = get_meta(self.current_media, meta_idx);
            if p.is_null() {
                return String::new();
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            if let Some(free_fn) = self.api.vlc_free {
                free_fn(p as *mut c_void);
            }
            s
        }
    }

    fn collect_tracks(
        &self,
        desc_fn: Option<FnTrackDesc>,
    ) -> Vec<TrackInfo> {
        let Some(get_desc) = desc_fn else {
            return Vec::new();
        };
        let mut out = Vec::new();
        unsafe {
            let head = get_desc(self.player);
            let mut cur = head;
            while !cur.is_null() {
                let id = (*cur).id;
                let name = if (*cur).name.is_null() {
                    format!("Track {id}")
                } else {
                    CStr::from_ptr((*cur).name).to_string_lossy().into_owned()
                };
                out.push(TrackInfo { id, name });
                cur = (*cur).next;
            }
            if !head.is_null() {
                if let Some(rel) = self.api.track_description_list_release {
                    rel(head);
                }
            }
        }
        out
    }

    fn arm_volume_sync(&mut self) {
        self.volume_sync_needed = true;
        self.volume_sync_ticks = 20;
    }

    fn apply_volume_and_mute(&self) {
        if self.player.is_null() {
            return;
        }
        let vol_pct = (self.volume * 100.0).round().clamp(0.0, 150.0) as c_int;
        unsafe {
            (self.api.audio_set_volume)(self.player, vol_pct);
            (self.api.audio_set_mute)(self.player, if self.muted { 1 } else { 0 });
        }
    }

    fn sync_volume_if_needed(&mut self, st: c_int) {
        if self.player.is_null() || (st != 2 && st != 3) {
            return;
        }
        let desired_pct = (self.volume * 100.0).round().clamp(0.0, 150.0) as c_int;
        if let Some(get_vol) = self.api.audio_get_volume {
            let actual_vol = unsafe { get_vol(self.player) };
            let actual_mute = self.api.audio_get_mute.map(|f| unsafe { f(self.player) });
            match evaluate_volume_sync(actual_vol, desired_pct, actual_mute, self.muted) {
                VolumeSyncAction::NotReady => {
                    self.volume_sync_needed = true;
                    if st == 3 {
                        self.apply_volume_and_mute();
                    }
                }
                VolumeSyncAction::NeedsApply => {
                    self.apply_volume_and_mute();
                    self.volume_sync_needed = true;
                    self.volume_sync_ticks = self.volume_sync_ticks.max(5);
                }
                VolumeSyncAction::Synced => {
                    self.volume_sync_ticks = self.volume_sync_ticks.saturating_sub(1);
                    if self.volume_sync_ticks == 0 {
                        self.volume_sync_needed = false;
                    }
                }
            }
        } else if self.volume_sync_needed && st == 3 {
            self.apply_volume_and_mute();
            self.volume_sync_ticks = self.volume_sync_ticks.saturating_sub(1);
            if self.volume_sync_ticks == 0 {
                self.volume_sync_needed = false;
            }
        }
    }

    fn release_current_media(&mut self) {
        if !self.current_media.is_null() {
            unsafe { (self.api.media_release)(self.current_media) };
            self.current_media = std::ptr::null_mut();
        }
    }

    fn clear_video_buffer(&mut self) {
        if let Some(surf) = self.surface.as_ref() {
            if let Ok(mut guard) = surf.ready.lock() {
                *guard = None;
            }
        }
    }

    fn refresh_metadata_if_needed(&mut self) {
        if self.meta_refreshed || self.current_media.is_null() {
            return;
        }
        let title = self.read_media_meta(0);
        if !title.is_empty() {
            self.meta.title = title;
        }
        let artist = self.read_media_meta(1);
        if !artist.is_empty() {
            self.meta.artist = artist;
        }
        let genre = self.read_media_meta(2);
        if !genre.is_empty() {
            self.meta.genre = genre;
        }
        let album = self.read_media_meta(4);
        if !album.is_empty() {
            self.meta.album = album;
        }
        if let Some(get_sz) = self.api.video_get_size {
            let mut w: c_uint = 0;
            let mut h: c_uint = 0;
            if unsafe { get_sz(self.player, 0, &mut w, &mut h) } == 0 && w > 0 && h > 0 {
                self.meta.video_dims = Some((w, h));
            }
        }
        self.meta_refreshed = true;
    }

    fn cancel_analysis(&mut self) {
        if let Some(job) = self.analysis.take() {
            job.cancel();
        }
    }

    fn clear_vis_cache(&mut self) {
        self.spectrum_cache = [0.0; 16];
        self.waveform_cache = [0.0; 64];
        self.band_energy_cache = (0.0, 0.0, 0.0);
    }

    fn update_visualizer(&mut self, playing: bool, pos_secs: f64) {
        if !playing {
            for s in &mut self.spectrum_cache {
                *s *= 0.72;
                if *s < 1e-4 {
                    *s = 0.0;
                }
            }
            for w in &mut self.waveform_cache {
                *w *= 0.65;
                if w.abs() < 1e-4 {
                    *w = 0.0;
                }
            }
            let (b, m, t) = self.band_energy_cache;
            let snap = |v: f32| if v < 1e-4 { 0.0 } else { v };
            self.band_energy_cache = (snap(b * 0.72), snap(m * 0.72), snap(t * 0.72));
            return;
        }

        if let Some(vis) = self.analysis.as_ref().and_then(|a| a.sample_at(pos_secs)) {
            let gain = if self.muted {
                0.0
            } else {
                self.volume.clamp(0.0, 1.5)
            };
            for (slot, &target) in self.spectrum_cache.iter_mut().zip(vis.spectrum.iter()) {
                let scaled = (target * gain).clamp(0.0, 1.0);
                *slot = *slot * 0.25 + scaled * 0.75;
            }
            for (slot, &sample) in self.waveform_cache.iter_mut().zip(vis.waveform.iter()) {
                *slot = (sample * gain).clamp(-1.0, 1.0);
            }
            self.band_energy_cache = AudioVisFrame::energies_from_spectrum(&self.spectrum_cache);
            return;
        }

        // Smooth fallback while decoding in the background, or for streams/unsupported containers.
        let level = if self.muted {
            0.05
        } else {
            self.volume.clamp(0.15, 1.2)
        };
        for (i, slot) in self.spectrum_cache.iter_mut().enumerate() {
            let phase = pos_secs * (4.0 + i as f64 * 0.73) + i as f64 * 0.6;
            let envelope = 0.45 + 0.55 * (phase.sin() * 0.5 + (phase * 1.9).cos() * 0.5).abs();
            let rolloff = 1.0 - (i as f32 * 0.025);
            let target = (envelope as f32 * level * rolloff).clamp(0.06, 1.0);
            *slot = *slot * 0.4 + target * 0.6;
        }
        let wf_amp = (level * 0.35).clamp(0.0, 0.75);
        for (i, slot) in self.waveform_cache.iter_mut().enumerate() {
            let t = i as f64 / 64.0;
            let val = (t * std::f64::consts::TAU * 2.0 + pos_secs * 9.0).sin() * 0.6
                + (t * std::f64::consts::TAU * 5.0 - pos_secs * 13.0).cos() * 0.4;
            *slot = (val as f32 * wf_amp).clamp(-1.0, 1.0);
        }
        self.band_energy_cache = AudioVisFrame::energies_from_spectrum(&self.spectrum_cache);
    }
}

impl MediaBackend for LibVlcBackend {
    fn backend_name(&self) -> &str {
        "VideoLAN libVLC"
    }

    fn backend_details(&self) -> String {
        format!("libVLC {} ({})", self.version, self.vlc_dir.display())
    }

    fn supports_video(&self) -> bool {
        true
    }

    fn open_path(&mut self, path: &Path) -> Result<(), String> {
        self.stop();
        self.clear_video_buffer();
        self.release_current_media();

        let path_str = path.to_string_lossy().into_owned();
        let c_path = CString::new(path_str.as_str()).map_err(|_| "Invalid NUL in media path")?;
        let media = unsafe { (self.api.media_new_path)(self.instance, c_path.as_ptr()) };
        if media.is_null() {
            return Err(format!("libVLC could not open {}", path.display()));
        }
        if let Some(parse) = self.api.media_parse {
            unsafe { parse(media) };
        }
        unsafe { (self.api.player_set_media)(self.player, media) };
        self.current_media = media;
        self.meta = MediaMetaInfo {
            title: path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Media")
                .to_string(),
            source_label: path_str,
            codec_summary: format!("libVLC {}", self.version),
            ..Default::default()
        };
        self.meta_refreshed = false;
        self.refresh_metadata_if_needed();
        self.analysis = Some(spawn_track_analysis(path.to_path_buf()));
        self.arm_volume_sync();
        self.play()
    }

    fn open_url(&mut self, url: &str) -> Result<(), String> {
        self.stop();
        self.clear_video_buffer();
        self.release_current_media();

        let trimmed = url.trim();
        let c_url = CString::new(trimmed).map_err(|_| "Invalid NUL in URL")?;
        let media = unsafe { (self.api.media_new_location)(self.instance, c_url.as_ptr()) };
        if media.is_null() {
            return Err(format!("libVLC could not open stream {trimmed}"));
        }
        unsafe { (self.api.player_set_media)(self.player, media) };
        self.current_media = media;
        self.meta = MediaMetaInfo {
            title: trimmed.to_string(),
            source_label: trimmed.to_string(),
            codec_summary: format!("Stream • libVLC {}", self.version),
            ..Default::default()
        };
        self.meta_refreshed = false;
        self.arm_volume_sync();
        self.play()
    }

    fn play(&mut self) -> Result<(), String> {
        if self.player.is_null() {
            return Err("libVLC player not initialized".to_string());
        }
        let rc = unsafe { (self.api.player_play)(self.player) };
        if rc != 0 {
            return Err("libVLC failed to start playback".to_string());
        }
        self.arm_volume_sync();
        self.apply_volume_and_mute();
        let _ = unsafe { (self.api.player_set_rate)(self.player, self.rate) };
        Ok(())
    }

    fn pause(&mut self, paused: bool) -> Result<(), String> {
        if self.player.is_null() {
            return Err("libVLC player not initialized".to_string());
        }
        unsafe { (self.api.player_set_pause)(self.player, if paused { 1 } else { 0 }) };
        Ok(())
    }

    fn stop(&mut self) {
        self.cancel_analysis();
        if !self.player.is_null() {
            unsafe { (self.api.player_stop)(self.player) };
        }
        self.clear_vis_cache();
    }

    fn seek_secs(&mut self, secs: f64) -> Result<(), String> {
        if self.player.is_null() {
            return Err("libVLC player not initialized".to_string());
        }
        let ms = (secs.max(0.0) * 1000.0).round() as i64;
        unsafe { (self.api.player_set_time)(self.player, ms) };
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.5);
        self.arm_volume_sync();
        self.apply_volume_and_mute();
    }

    fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.arm_volume_sync();
        self.apply_volume_and_mute();
    }

    fn set_rate(&mut self, rate: f32) -> Result<(), String> {
        self.rate = rate.clamp(0.25, 3.0);
        if !self.player.is_null() {
            unsafe { (self.api.player_set_rate)(self.player, self.rate) };
        }
        Ok(())
    }

    fn state(&mut self) -> PlaybackSnapshot {
        if self.player.is_null() {
            return PlaybackSnapshot::default();
        }
        // libvlc_state_t: 0 NothingSpecial, 1 Opening, 2 Buffering, 3 Playing, 4 Paused, 5 Stopped, 6 Ended, 7 Error
        let st = unsafe { (self.api.player_get_state)(self.player) };
        if st == 2 || st == 3 {
            self.sync_volume_if_needed(st);
        }
        let time_ms = unsafe { (self.api.player_get_time)(self.player) }.max(0);
        let len_ms = unsafe { (self.api.player_get_length)(self.player) }.max(0);
        let pos_secs = time_ms as f64 / 1000.0;
        let dur_secs = len_ms as f64 / 1000.0;

        let is_playing = matches!(st, 1..=3);
        let is_paused = st == 4;
        let is_ended = st == 6;

        if is_playing {
            self.refresh_metadata_if_needed();
        }
        self.update_visualizer(is_playing, pos_secs);

        let audio_tracks = self.collect_tracks(self.api.audio_get_track_description);
        let subtitle_tracks = self.collect_tracks(self.api.video_get_spu_description);
        let active_audio_track = self
            .api
            .audio_get_track
            .map(|f| unsafe { f(self.player) })
            .unwrap_or(-1);
        let active_subtitle_track = self
            .api
            .video_get_spu
            .map(|f| unsafe { f(self.player) })
            .unwrap_or(-1);

        PlaybackSnapshot {
            is_playing,
            is_paused,
            is_ended,
            position_secs: pos_secs,
            duration_secs: dur_secs,
            meta: self.meta.clone(),
            audio_tracks,
            subtitle_tracks,
            active_audio_track,
            active_subtitle_track,
        }
    }

    fn select_audio_track(&mut self, track_id: i32) -> Result<(), String> {
        let Some(set_fn) = self.api.audio_set_track else {
            return Err("Audio track switching unavailable".to_string());
        };
        if unsafe { set_fn(self.player, track_id) } != 0 {
            return Err("Could not switch audio track".to_string());
        }
        self.arm_volume_sync();
        self.apply_volume_and_mute();
        Ok(())
    }

    fn select_subtitle_track(&mut self, track_id: i32) -> Result<(), String> {
        let Some(set_fn) = self.api.video_set_spu else {
            return Err("Subtitle switching unavailable".to_string());
        };
        if unsafe { set_fn(self.player, track_id) } != 0 {
            return Err("Could not switch subtitle track".to_string());
        }
        Ok(())
    }

    fn add_subtitle_file(&mut self, path: &Path) -> Result<(), String> {
        let Some(add_fn) = self.api.add_slave else {
            return Err("External subtitles require libVLC 3.x".to_string());
        };
        let uri = path_to_file_uri(path);
        let c_uri = CString::new(uri).map_err(|_| "Invalid subtitle path")?;
        // libvlc_media_slave_type_subtitle = 0
        if unsafe { add_fn(self.player, 0, c_uri.as_ptr(), 1) } != 0 {
            return Err("Failed to load subtitle file".to_string());
        }
        Ok(())
    }

    fn set_aspect_ratio(&mut self, aspect: AspectRatio) {
        let Some(set_aspect) = self.api.video_set_aspect_ratio else {
            return;
        };
        if let Some(s) = aspect.libvlc_str() {
            if let Ok(cs) = CString::new(s) {
                unsafe { set_aspect(self.player, cs.as_ptr()) };
            }
        } else {
            unsafe { set_aspect(self.player, std::ptr::null()) };
        }
    }

    fn set_eq(&mut self, eq: &EqSettings) {
        let (Some(eq_new), Some(eq_rel), Some(set_pre), Some(set_band), Some(set_player_eq)) = (
            self.api.eq_new,
            self.api.eq_release,
            self.api.eq_set_preamp,
            self.api.eq_set_amp_at_index,
            self.api.player_set_equalizer,
        ) else {
            return;
        };

        unsafe {
            if !eq.enabled {
                let _ = set_player_eq(self.player, std::ptr::null_mut());
                if !self.eq_ptr.is_null() {
                    eq_rel(self.eq_ptr);
                    self.eq_ptr = std::ptr::null_mut();
                }
                return;
            }
            if self.eq_ptr.is_null() {
                self.eq_ptr = eq_new();
            }
            if !self.eq_ptr.is_null() {
                let _ = set_pre(self.eq_ptr, eq.preamp_db.clamp(-20.0, 20.0));
                for (idx, val) in eq.bands_db.iter().enumerate() {
                    let _ = set_band(self.eq_ptr, val.clamp(-20.0, 20.0), idx as c_uint);
                }
                let _ = set_player_eq(self.player, self.eq_ptr);
            }
        }
    }

    fn take_video_frame(&mut self) -> Option<VideoFrame> {
        let surf = self.surface.as_ref()?;
        let mut guard = surf.ready.lock().ok()?;
        let (width, height, rgba) = guard.take()?;
        Some(VideoFrame {
            width,
            height,
            rgba,
        })
    }

    fn spectrum_levels(&self) -> [f32; 16] {
        self.spectrum_cache
    }

    fn waveform_samples(&self) -> [f32; 64] {
        self.waveform_cache
    }

    fn band_energies(&self) -> (f32, f32, f32) {
        self.band_energy_cache
    }

    fn shutdown(&mut self) {
        self.stop();
        if !self.player.is_null() {
            if let Some(set_cb) = self.api.video_set_callbacks {
                unsafe { set_cb(self.player, None, None, None, std::ptr::null_mut()) };
            }
            if let Some(set_fmt) = self.api.video_set_format_callbacks {
                unsafe { set_fmt(self.player, None, None) };
            }
            if let Some(set_eq) = self.api.player_set_equalizer {
                unsafe { set_eq(self.player, std::ptr::null_mut()) };
            }
        }
        if !self.eq_ptr.is_null() {
            if let Some(eq_rel) = self.api.eq_release {
                unsafe { eq_rel(self.eq_ptr) };
            }
            self.eq_ptr = std::ptr::null_mut();
        }
        self.release_current_media();
        if !self.player.is_null() {
            unsafe { (self.api.player_release)(self.player) };
            self.player = std::ptr::null_mut();
        }
        if !self.instance.is_null() {
            unsafe { (self.api.release)(self.instance) };
            self.instance = std::ptr::null_mut();
        }
        self.surface = None;
    }
}

impl Drop for LibVlcBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let clean = raw.trim_start_matches("//?/");
    if clean.starts_with('/') {
        format!("file://{clean}")
    } else {
        format!("file:///{clean}")
    }
}

#[cfg(test)]
mod tests {
    use super::{evaluate_volume_sync, VolumeSyncAction};

    #[test]
    fn evaluate_volume_sync_detects_not_ready() {
        assert_eq!(
            evaluate_volume_sync(-1, 150, None, false),
            VolumeSyncAction::NotReady
        );
        assert_eq!(
            evaluate_volume_sync(-1, 100, Some(0), false),
            VolumeSyncAction::NotReady
        );
    }

    #[test]
    fn evaluate_volume_sync_detects_volume_and_mute_mismatch() {
        assert_eq!(
            evaluate_volume_sync(100, 150, Some(0), false),
            VolumeSyncAction::NeedsApply
        );
        assert_eq!(
            evaluate_volume_sync(150, 40, Some(0), false),
            VolumeSyncAction::NeedsApply
        );
        assert_eq!(
            evaluate_volume_sync(150, 150, Some(0), true),
            VolumeSyncAction::NeedsApply
        );
        assert_eq!(
            evaluate_volume_sync(150, 150, Some(1), false),
            VolumeSyncAction::NeedsApply
        );
    }

    #[test]
    fn evaluate_volume_sync_accepts_synced_state() {
        assert_eq!(
            evaluate_volume_sync(150, 150, Some(0), false),
            VolumeSyncAction::Synced
        );
        assert_eq!(
            evaluate_volume_sync(149, 150, Some(0), false),
            VolumeSyncAction::Synced
        );
        assert_eq!(
            evaluate_volume_sync(150, 150, Some(1), true),
            VolumeSyncAction::Synced
        );
        assert_eq!(
            evaluate_volume_sync(150, 150, None, false),
            VolumeSyncAction::Synced
        );
    }
}
