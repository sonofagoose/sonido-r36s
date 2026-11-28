//! Zero-sysroot `dlopen("libasound.so.2")` stereo PCM playback backend.
//!
//! Opens `hw:0,0` directly at 48 kHz / 128 frames (2.67 ms) on Black (`aarch64`)
//! and `default` (PipeWire ALSA) on the laptop (`x86_64`), with zero link-time
//! ALSA dependency so cross-compilation requires no ARM sysroot.

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr;

use libloading::Library;

const SND_PCM_STREAM_PLAYBACK: c_int = 0;
const SND_PCM_ACCESS_RW_INTERLEAVED: c_int = 3;
const SND_PCM_FORMAT_S16_LE: c_int = 2;
const SND_PCM_FORMAT_S32_LE: c_int = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SampleFmt {
    S32,
    S16,
}

struct AlsaApi {
    _lib: Library,
    pcm_open: unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int,
    pcm_close: unsafe extern "C" fn(*mut c_void) -> c_int,
    pcm_prepare: unsafe extern "C" fn(*mut c_void) -> c_int,
    pcm_recover: unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int,
    pcm_writei: unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_long,
    strerror: unsafe extern "C" fn(c_int) -> *const c_char,
    hw_malloc: unsafe extern "C" fn(*mut *mut c_void) -> c_int,
    hw_free: unsafe extern "C" fn(*mut c_void),
    hw_any: unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int,
    hw_set_access: unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> c_int,
    hw_set_format: unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> c_int,
    hw_set_channels: unsafe extern "C" fn(*mut c_void, *mut c_void, c_uint) -> c_int,
    hw_set_rate_near: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_uint, *mut c_int) -> c_int,
    hw_set_period_size_near:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_ulong, *mut c_int) -> c_int,
    hw_set_buffer_size_near: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_ulong) -> c_int,
    hw_params: unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int,
}

macro_rules! load_alsa {
    ($lib:expr, $name:literal) => {{
        let sym = $lib
            .get::<*const c_void>($name)
            .map_err(|e| format!("missing ALSA symbol {:?}: {e}", $name))?;
        std::mem::transmute_copy(&*sym)
    }};
}

pub struct AlsaOut {
    api: AlsaApi,
    pcm: *mut c_void,
    fmt: SampleFmt,
    pub sample_rate: u32,
    pub period_frames: usize,
    pub device_name: String,
    pub xrun_count: u64,
    scratch_s32: Vec<i32>,
    scratch_s16: Vec<i16>,
}

// `AlsaOut` is created and owned exclusively by the dedicated audio thread.
unsafe impl Send for AlsaOut {}

impl AlsaOut {
    pub fn open(preferred_rate: u32, preferred_period: usize) -> Result<Self, String> {
        let lib = unsafe {
            Library::new("libasound.so.2")
                .or_else(|_| Library::new("libasound.so"))
                .map_err(|e| format!("failed to dlopen libasound: {e}"))?
        };
        let api = unsafe {
            AlsaApi {
                pcm_open: load_alsa!(lib, b"snd_pcm_open\0"),
                pcm_close: load_alsa!(lib, b"snd_pcm_close\0"),
                pcm_prepare: load_alsa!(lib, b"snd_pcm_prepare\0"),
                pcm_recover: load_alsa!(lib, b"snd_pcm_recover\0"),
                pcm_writei: load_alsa!(lib, b"snd_pcm_writei\0"),
                strerror: load_alsa!(lib, b"snd_strerror\0"),
                hw_malloc: load_alsa!(lib, b"snd_pcm_hw_params_malloc\0"),
                hw_free: load_alsa!(lib, b"snd_pcm_hw_params_free\0"),
                hw_any: load_alsa!(lib, b"snd_pcm_hw_params_any\0"),
                hw_set_access: load_alsa!(lib, b"snd_pcm_hw_params_set_access\0"),
                hw_set_format: load_alsa!(lib, b"snd_pcm_hw_params_set_format\0"),
                hw_set_channels: load_alsa!(lib, b"snd_pcm_hw_params_set_channels\0"),
                hw_set_rate_near: load_alsa!(lib, b"snd_pcm_hw_params_set_rate_near\0"),
                hw_set_period_size_near: load_alsa!(lib, b"snd_pcm_hw_params_set_period_size_near\0"),
                hw_set_buffer_size_near: load_alsa!(lib, b"snd_pcm_hw_params_set_buffer_size_near\0"),
                hw_params: load_alsa!(lib, b"snd_pcm_hw_params\0"),
                _lib: lib,
            }
        };

        let candidates: &[&str] = if cfg!(target_arch = "aarch64") {
            &["hw:0,0", "plughw:0,0", "default"]
        } else {
            &["default", "pipewire", "pulse"]
        };

        let mut last_err = String::from("no ALSA device matched");
        for &dev in candidates {
            match Self::try_open_dev(&api, dev, preferred_rate, preferred_period) {
                Ok((pcm, fmt, rate, period)) => {
                    return Ok(Self {
                        api,
                        pcm,
                        fmt,
                        sample_rate: rate,
                        period_frames: period,
                        device_name: dev.to_string(),
                        xrun_count: 0,
                        scratch_s32: vec![0; period * 2],
                        scratch_s16: vec![0; period * 2],
                    });
                }
                Err(e) => last_err = format!("{dev}: {e}"),
            }
        }
        Err(last_err)
    }

    fn err_str(api: &AlsaApi, code: c_int) -> String {
        unsafe {
            let p = (api.strerror)(code);
            if p.is_null() {
                format!("err {code}")
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }

    fn try_open_dev(
        api: &AlsaApi,
        dev: &str,
        preferred_rate: u32,
        preferred_period: usize,
    ) -> Result<(*mut c_void, SampleFmt, u32, usize), String> {
        let cdev = CString::new(dev).unwrap();
        let mut pcm: *mut c_void = ptr::null_mut();
        let rc = unsafe { (api.pcm_open)(&mut pcm, cdev.as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) };
        if rc < 0 || pcm.is_null() {
            return Err(Self::err_str(api, rc));
        }

        let mut hw: *mut c_void = ptr::null_mut();
        unsafe {
            if (api.hw_malloc)(&mut hw) < 0 {
                (api.pcm_close)(pcm);
                return Err("hw_params_malloc failed".into());
            }
            let init_res = (|| -> Result<(SampleFmt, u32, usize), String> {
                let rc = (api.hw_any)(pcm, hw);
                if rc < 0 {
                    return Err(Self::err_str(api, rc));
                }
                let rc = (api.hw_set_access)(pcm, hw, SND_PCM_ACCESS_RW_INTERLEAVED);
                if rc < 0 {
                    return Err(Self::err_str(api, rc));
                }

                // Prefer S32_LE on hardware codec (RK817 native), fallback to S16_LE.
                let fmt = if (api.hw_set_format)(pcm, hw, SND_PCM_FORMAT_S32_LE) == 0 {
                    SampleFmt::S32
                } else if (api.hw_set_format)(pcm, hw, SND_PCM_FORMAT_S16_LE) == 0 {
                    SampleFmt::S16
                } else {
                    return Err("neither S32_LE nor S16_LE supported".into());
                };

                let rc = (api.hw_set_channels)(pcm, hw, 2);
                if rc < 0 {
                    return Err(Self::err_str(api, rc));
                }
                let mut rate: c_uint = preferred_rate;
                let mut dir: c_int = 0;
                let rc = (api.hw_set_rate_near)(pcm, hw, &mut rate, &mut dir);
                if rc < 0 {
                    return Err(Self::err_str(api, rc));
                }

                let mut period: c_ulong = preferred_period as c_ulong;
                let mut pdir: c_int = 0;
                let _ = (api.hw_set_period_size_near)(pcm, hw, &mut period, &mut pdir);
                let mut buffer: c_ulong = period * if cfg!(target_arch = "aarch64") { 3 } else { 4 };
                let _ = (api.hw_set_buffer_size_near)(pcm, hw, &mut buffer);

                let rc = (api.hw_params)(pcm, hw);
                if rc < 0 {
                    return Err(Self::err_str(api, rc));
                }
                let rc = (api.pcm_prepare)(pcm);
                if rc < 0 {
                    return Err(Self::err_str(api, rc));
                }
                Ok((fmt, rate, (period as usize).clamp(64, 2048)))
            })();
            (api.hw_free)(hw);
            match init_res {
                Ok((fmt, rate, period)) => Ok((pcm, fmt, rate, period)),
                Err(e) => {
                    (api.pcm_close)(pcm);
                    Err(e)
                }
            }
        }
    }

    /// Write interleaved stereo floats in `[-1.0, 1.0]` to ALSA, recovering cleanly from xruns.
    pub fn write_stereo(&mut self, left: &[f32], right: &[f32]) -> Result<(), String> {
        let frames = left.len().min(right.len());
        match self.fmt {
            SampleFmt::S32 => {
                if self.scratch_s32.len() < frames * 2 {
                    self.scratch_s32.resize(frames * 2, 0);
                }
                for i in 0..frames {
                    self.scratch_s32[i * 2] =
                        (left[i].clamp(-1.0, 1.0) * 2_147_483_520.0) as i32;
                    self.scratch_s32[i * 2 + 1] =
                        (right[i].clamp(-1.0, 1.0) * 2_147_483_520.0) as i32;
                }
                self.write_raw(self.scratch_s32.as_ptr() as *const c_void, frames, 8)
            }
            SampleFmt::S16 => {
                if self.scratch_s16.len() < frames * 2 {
                    self.scratch_s16.resize(frames * 2, 0);
                }
                for i in 0..frames {
                    self.scratch_s16[i * 2] = (left[i].clamp(-1.0, 1.0) * 32767.0) as i16;
                    self.scratch_s16[i * 2 + 1] = (right[i].clamp(-1.0, 1.0) * 32767.0) as i16;
                }
                self.write_raw(self.scratch_s16.as_ptr() as *const c_void, frames, 4)
            }
        }
    }

    fn write_raw(&mut self, ptr: *const c_void, frames: usize, bytes_per_frame: usize) -> Result<(), String> {
        let mut offset = 0usize;
        while offset < frames {
            let chunk_ptr = unsafe { (ptr as *const u8).add(offset * bytes_per_frame) as *const c_void };
            let n = unsafe { (self.api.pcm_writei)(self.pcm, chunk_ptr, (frames - offset) as c_ulong) };
            if n < 0 {
                self.xrun_count += 1;
                if self.xrun_count <= 5 || self.xrun_count.is_multiple_of(25) {
                    eprintln!(
                        "[handy-audio] ALSA recover #{} ({})",
                        self.xrun_count,
                        Self::err_str(&self.api, n as c_int)
                    );
                }
                let rec = unsafe { (self.api.pcm_recover)(self.pcm, n as c_int, 1) };
                if rec < 0 {
                    return Err(Self::err_str(&self.api, rec));
                }
            } else {
                offset += n as usize;
            }
        }
        Ok(())
    }
}

impl Drop for AlsaOut {
    fn drop(&mut self) {
        if !self.pcm.is_null() {
            unsafe {
                (self.api.pcm_close)(self.pcm);
            }
            self.pcm = ptr::null_mut();
        }
    }
}

/// Request `SCHED_FIFO` priority and pin the RT audio thread exclusively to core 2 on R36S
/// (leaving cores 0-1 for the 60 fps UI and core 3 for `dw-mci` storage IRQs).
pub fn elevate_realtime_thread(priority: i32) {
    unsafe {
        #[cfg(target_arch = "aarch64")]
        {
            let mut set: libc::cpu_set_t = std::mem::zeroed();
            libc::CPU_ZERO(&mut set);
            libc::CPU_SET(2, &mut set);
            let _ = libc::pthread_setaffinity_np(
                libc::pthread_self(),
                std::mem::size_of::<libc::cpu_set_t>(),
                &set,
            );
        }
        let param = libc::sched_param {
            sched_priority: priority,
        };
        let _ = libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_FIFO, &param);
    }
}
