use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Sample, SampleFormat, StreamConfig};

use crate::buffer::AudioBuffer;

/// Description of an available audio hardware input or output device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub is_default: bool,
}

/// Lists available audio input (microphone / line-in) devices.
pub fn list_input_devices() -> Vec<DeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            let is_default = default_name.as_deref() == Some(name.as_str());
            out.push(DeviceInfo { name, is_default });
        }
    }
    out
}

/// Lists available audio output (speaker / headphone) devices.
pub fn list_output_devices() -> Vec<DeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|d| d.name().ok());
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            let is_default = default_name.as_deref() == Some(name.as_str());
            out.push(DeviceInfo { name, is_default });
        }
    }
    out
}

fn find_input_device(device_name: Option<&str>) -> Result<Device, String> {
    let host = cpal::default_host();
    if let Some(target) = device_name.filter(|s| !s.trim().is_empty()) {
        let devices = host
            .input_devices()
            .map_err(|e| format!("Failed to enumerate input devices: {e}"))?;
        for dev in devices {
            if dev.name().ok().as_deref() == Some(target) {
                return Ok(dev);
            }
        }
        return Err(format!("Input audio device not found: {target}"));
    }
    host.default_input_device()
        .ok_or_else(|| "No default audio input device available".to_string())
}

fn find_output_device(device_name: Option<&str>) -> Result<Device, String> {
    let host = cpal::default_host();
    if let Some(target) = device_name.filter(|s| !s.trim().is_empty()) {
        let devices = host
            .output_devices()
            .map_err(|e| format!("Failed to enumerate output devices: {e}"))?;
        for dev in devices {
            if dev.name().ok().as_deref() == Some(target) {
                return Ok(dev);
            }
        }
        return Err(format!("Output audio device not found: {target}"));
    }
    host.default_output_device()
        .ok_or_else(|| "No default audio output device available".to_string())
}

/// Lazy audio capture stream. Hardware is opened only when `AudioRecorder::start` is called.
pub struct AudioRecorder {
    sample_rate: u32,
    channels: u16,
    samples: Arc<Mutex<Vec<f32>>>,
    frames_captured: Arc<AtomicUsize>,
    live_peak_bits: Arc<AtomicU32>,
    stop_tx: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl AudioRecorder {
    /// Opens an input device (or the default input device when `None`) and begins capturing audio.
    pub fn start(device_name: Option<&str>) -> Result<Self, String> {
        let target_name = device_name.map(str::to_string);
        let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
        let frames_captured = Arc::new(AtomicUsize::new(0));
        let live_peak_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));

        let samples_bg = Arc::clone(&samples);
        let frames_bg = Arc::clone(&frames_captured);
        let peak_bg = Arc::clone(&live_peak_bits);

        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(u32, u16), String>>(1);
        let (stop_tx, stop_rx) = mpsc::channel::<()>();

        let thread = thread::Builder::new()
            .name("octoking-audio-rec".to_string())
            .spawn(move || {
                run_recorder_thread(
                    target_name.as_deref(),
                    samples_bg,
                    frames_bg,
                    peak_bg,
                    init_tx,
                    stop_rx,
                );
            })
            .map_err(|e| format!("Failed to spawn audio recorder thread: {e}"))?;

        let (sample_rate, channels) = match init_rx.recv() {
            Ok(Ok(info)) => info,
            Ok(Err(err)) => {
                let _ = thread.join();
                return Err(err);
            }
            Err(_) => {
                let _ = thread.join();
                return Err("Audio recorder thread terminated unexpectedly".to_string());
            }
        };

        Ok(Self {
            sample_rate,
            channels,
            samples,
            frames_captured,
            live_peak_bits,
            stop_tx: Some(stop_tx),
            thread: Some(thread),
        })
    }

    /// Instantaneous peak amplitude (0.0..=1.0+) from the most recent captured audio block.
    pub fn live_peak(&self) -> f32 {
        f32::from_bits(self.live_peak_bits.load(Ordering::Relaxed))
    }

    /// Elapsed recorded duration in seconds.
    pub fn elapsed_secs(&self) -> f32 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.frames_captured.load(Ordering::Relaxed) as f32 / self.sample_rate as f32
    }

    /// Hardware sample rate of this recording session.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Hardware channel count of this recording session.
    pub fn channels(&self) -> u16 {
        self.channels
    }

    fn shutdown_thread(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }

    /// Stops recording, closes the input stream, and returns the captured `AudioBuffer`.
    pub fn stop(mut self) -> AudioBuffer {
        self.shutdown_thread();
        let captured = self
            .samples
            .lock()
            .map(|mut guard| std::mem::take(&mut *guard))
            .unwrap_or_default();
        AudioBuffer {
            samples: captured,
            channels: self.channels.max(1),
            sample_rate: self.sample_rate.max(1),
        }
    }
}

impl Drop for AudioRecorder {
    fn drop(&mut self) {
        self.shutdown_thread();
    }
}

fn run_recorder_thread(
    device_name: Option<&str>,
    samples: Arc<Mutex<Vec<f32>>>,
    frames_captured: Arc<AtomicUsize>,
    live_peak_bits: Arc<AtomicU32>,
    init_tx: mpsc::SyncSender<Result<(u32, u16), String>>,
    stop_rx: Receiver<()>,
) {
    let device = match find_input_device(device_name) {
        Ok(d) => d,
        Err(e) => {
            let _ = init_tx.send(Err(e));
            return;
        }
    };

    let supported = match device.default_input_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            let _ = init_tx.send(Err(format!("Failed to query default input config: {e}")));
            return;
        }
    };

    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let sample_rate = config.sample_rate.0.max(1);
    let channels = config.channels.max(1);

    let err_fn = |err| {
        let _ = err;
    };

    let stream_res = match sample_format {
        SampleFormat::F32 => build_input_stream::<f32>(
            &device,
            &config,
            channels,
            samples,
            frames_captured,
            live_peak_bits,
            err_fn,
        ),
        SampleFormat::I16 => build_input_stream::<i16>(
            &device,
            &config,
            channels,
            samples,
            frames_captured,
            live_peak_bits,
            err_fn,
        ),
        SampleFormat::U16 => build_input_stream::<u16>(
            &device,
            &config,
            channels,
            samples,
            frames_captured,
            live_peak_bits,
            err_fn,
        ),
        other => Err(format!("Unsupported input sample format: {other:?}")),
    };

    let stream = match stream_res {
        Ok(s) => s,
        Err(e) => {
            let _ = init_tx.send(Err(e));
            return;
        }
    };

    if let Err(e) = stream.play() {
        let _ = init_tx.send(Err(format!("Failed to start audio capture stream: {e}")));
        return;
    }

    let _ = init_tx.send(Ok((sample_rate, channels)));
    let _ = stop_rx.recv();
    drop(stream);
}

fn build_input_stream<T>(
    device: &Device,
    config: &StreamConfig,
    channels: u16,
    samples: Arc<Mutex<Vec<f32>>>,
    frames_captured: Arc<AtomicUsize>,
    live_peak_bits: Arc<AtomicU32>,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let ch = channels.max(1) as usize;
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let mut block_peak = 0.0_f32;
                if let Ok(mut buf) = samples.lock() {
                    buf.reserve(data.len());
                    for &raw in data {
                        let s = f32::from_sample(raw);
                        block_peak = block_peak.max(s.abs());
                        buf.push(s);
                    }
                }
                frames_captured.fetch_add(data.len() / ch, Ordering::Relaxed);
                live_peak_bits.store(block_peak.to_bits(), Ordering::Relaxed);
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("Failed to build input stream: {e}"))
}

struct PlayerShared {
    paused: AtomicBool,
    finished: AtomicBool,
    loop_mode: AtomicBool,
    stream_pos_frame: AtomicUsize,
    live_peak_bits: AtomicU32,
}

/// Lazy audio playback stream. Never opens any hardware device until `play` is called.
pub struct AudioPlayer {
    shared: Arc<PlayerShared>,
    src_frames: usize,
    src_rate: u32,
    stream_rate: u32,
    stop_tx: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioPlayer {
    /// Creates an idle `AudioPlayer` without opening any hardware audio stream.
    pub fn new() -> Self {
        Self {
            shared: Arc::new(PlayerShared {
                paused: AtomicBool::new(false),
                finished: AtomicBool::new(true),
                loop_mode: AtomicBool::new(false),
                stream_pos_frame: AtomicUsize::new(0),
                live_peak_bits: AtomicU32::new(0.0_f32.to_bits()),
            }),
            src_frames: 0,
            src_rate: 44_100,
            stream_rate: 44_100,
            stop_tx: None,
            thread: None,
        }
    }

    /// Stops any active stream and begins playing `buf` lazily on the chosen (or default) device.
    pub fn play(
        &mut self,
        buf: AudioBuffer,
        device_name: Option<&str>,
        start_frame: usize,
        loop_mode: bool,
    ) -> Result<(), String> {
        self.stop();

        let src_frames = buf.frame_count();
        if src_frames == 0 || buf.channels == 0 {
            return Err("Cannot play an empty audio buffer".to_string());
        }

        let src_rate = buf.sample_rate.max(1);
        let clamped_start = start_frame.min(src_frames.saturating_sub(1));

        let shared = Arc::new(PlayerShared {
            paused: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            loop_mode: AtomicBool::new(loop_mode),
            stream_pos_frame: AtomicUsize::new(0),
            live_peak_bits: AtomicU32::new(0.0_f32.to_bits()),
        });

        let target_name = device_name.map(str::to_string);
        let shared_bg = Arc::clone(&shared);
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<u32, String>>(1);
        let (stop_tx, stop_rx) = mpsc::channel::<()>();

        let thread = thread::Builder::new()
            .name("octoking-audio-play".to_string())
            .spawn(move || {
                run_player_thread(
                    buf,
                    target_name.as_deref(),
                    clamped_start,
                    shared_bg,
                    init_tx,
                    stop_rx,
                );
            })
            .map_err(|e| format!("Failed to spawn audio playback thread: {e}"))?;

        let stream_rate = match init_rx.recv() {
            Ok(Ok(rate)) => rate,
            Ok(Err(err)) => {
                let _ = thread.join();
                return Err(err);
            }
            Err(_) => {
                let _ = thread.join();
                return Err("Audio playback thread terminated unexpectedly".to_string());
            }
        };

        self.shared = shared;
        self.src_frames = src_frames;
        self.src_rate = src_rate;
        self.stream_rate = stream_rate;
        self.stop_tx = Some(stop_tx);
        self.thread = Some(thread);
        Ok(())
    }

    /// Stops playback and closes any open hardware output stream.
    pub fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.shared.finished.store(true, Ordering::Relaxed);
        self.shared
            .live_peak_bits
            .store(0.0_f32.to_bits(), Ordering::Relaxed);
    }

    /// Pauses playback without closing the output stream.
    pub fn pause(&self) {
        self.shared.paused.store(true, Ordering::Relaxed);
        self.shared
            .live_peak_bits
            .store(0.0_f32.to_bits(), Ordering::Relaxed);
    }

    /// Resumes paused playback.
    pub fn resume(&self) {
        self.shared.paused.store(false, Ordering::Relaxed);
    }

    /// Returns `true` if playback is currently paused.
    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::Relaxed)
    }

    /// Returns `true` if playback has finished (or has not started).
    pub fn is_finished(&self) -> bool {
        self.shared.finished.load(Ordering::Relaxed)
    }

    /// Current playback head position in source buffer frames.
    pub fn position_frame(&self) -> usize {
        if self.src_frames == 0 || self.stream_rate == 0 {
            return 0;
        }
        let stream_pos = self.shared.stream_pos_frame.load(Ordering::Relaxed);
        let mapped =
            ((stream_pos as f64) * (self.src_rate as f64) / (self.stream_rate as f64)).round();
        (mapped as usize).min(self.src_frames)
    }

    /// Instantaneous output peak amplitude (0.0..=1.0+).
    pub fn live_peak(&self) -> f32 {
        f32::from_bits(self.shared.live_peak_bits.load(Ordering::Relaxed))
    }

    /// Enables or disables seamless loop playback.
    pub fn set_loop(&self, loop_mode: bool) {
        self.shared.loop_mode.store(loop_mode, Ordering::Relaxed);
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn adapt_buffer_for_stream(buf: &AudioBuffer, stream_rate: u32, stream_channels: u16) -> AudioBuffer {
    let resampled = if buf.sample_rate != stream_rate {
        buf.resample_to(stream_rate)
    } else {
        buf.clone()
    };

    let target_ch = stream_channels.max(1);
    if resampled.channels == target_ch {
        return resampled;
    }
    let frames = resampled.frame_count();
    let src_ch = resampled.channels.max(1) as usize;
    let dst_ch = target_ch as usize;
    let mut samples = Vec::with_capacity(frames * dst_ch);
    for f in 0..frames {
        let base = f * src_ch;
        for c in 0..dst_ch {
            let s = if c < src_ch {
                resampled.samples[base + c]
            } else {
                resampled.samples[base]
            };
            samples.push(s);
        }
    }
    AudioBuffer {
        samples,
        channels: target_ch,
        sample_rate: stream_rate,
    }
}

fn run_player_thread(
    buf: AudioBuffer,
    device_name: Option<&str>,
    start_src_frame: usize,
    shared: Arc<PlayerShared>,
    init_tx: mpsc::SyncSender<Result<u32, String>>,
    stop_rx: Receiver<()>,
) {
    let device = match find_output_device(device_name) {
        Ok(d) => d,
        Err(e) => {
            let _ = init_tx.send(Err(e));
            return;
        }
    };

    let supported = match device.default_output_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            let _ = init_tx.send(Err(format!("Failed to query default output config: {e}")));
            return;
        }
    };

    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let stream_rate = config.sample_rate.0.max(1);
    let stream_channels = config.channels.max(1);

    let src_rate = buf.sample_rate.max(1);
    let adapted = adapt_buffer_for_stream(&buf, stream_rate, stream_channels);
    let total_stream_frames = adapted.frame_count();
    let start_stream_frame = ((start_src_frame as f64) * (stream_rate as f64) / (src_rate as f64))
        .round() as usize;
    let start_stream_frame = start_stream_frame.min(total_stream_frames.saturating_sub(1));
    shared
        .stream_pos_frame
        .store(start_stream_frame, Ordering::Relaxed);

    let samples_arc = Arc::new(adapted.samples);
    let err_fn = |err| {
        let _ = err;
    };

    let stream_res = match sample_format {
        SampleFormat::F32 => build_output_stream::<f32>(
            &device,
            &config,
            stream_channels,
            total_stream_frames,
            samples_arc,
            Arc::clone(&shared),
            err_fn,
        ),
        SampleFormat::I16 => build_output_stream::<i16>(
            &device,
            &config,
            stream_channels,
            total_stream_frames,
            samples_arc,
            Arc::clone(&shared),
            err_fn,
        ),
        SampleFormat::U16 => build_output_stream::<u16>(
            &device,
            &config,
            stream_channels,
            total_stream_frames,
            samples_arc,
            Arc::clone(&shared),
            err_fn,
        ),
        other => Err(format!("Unsupported output sample format: {other:?}")),
    };

    let stream = match stream_res {
        Ok(s) => s,
        Err(e) => {
            let _ = init_tx.send(Err(e));
            return;
        }
    };

    if let Err(e) = stream.play() {
        let _ = init_tx.send(Err(format!("Failed to start audio playback stream: {e}")));
        return;
    }

    let _ = init_tx.send(Ok(stream_rate));
    let _ = stop_rx.recv();
    drop(stream);
}

fn build_output_stream<T>(
    device: &Device,
    config: &StreamConfig,
    channels: u16,
    total_frames: usize,
    samples: Arc<Vec<f32>>,
    shared: Arc<PlayerShared>,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let ch = channels.max(1) as usize;
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| {
                let out_frames = output.len() / ch;
                if shared.paused.load(Ordering::Relaxed)
                    || total_frames == 0
                    || shared.finished.load(Ordering::Relaxed)
                {
                    for s in output.iter_mut() {
                        *s = T::from_sample(0.0_f32);
                    }
                    shared
                        .live_peak_bits
                        .store(0.0_f32.to_bits(), Ordering::Relaxed);
                    return;
                }

                let mut pos = shared.stream_pos_frame.load(Ordering::Relaxed);
                let loop_mode = shared.loop_mode.load(Ordering::Relaxed);
                let mut block_peak = 0.0_f32;
                let mut reached_end = false;

                for f in 0..out_frames {
                    if pos >= total_frames {
                        if loop_mode {
                            pos = 0;
                        } else {
                            reached_end = true;
                            let out_base = f * ch;
                            for c in 0..ch {
                                output[out_base + c] = T::from_sample(0.0_f32);
                            }
                            continue;
                        }
                    }

                    let src_base = pos * ch;
                    let out_base = f * ch;
                    for c in 0..ch {
                        let v = samples[src_base + c].clamp(-1.0, 1.0);
                        block_peak = block_peak.max(v.abs());
                        output[out_base + c] = T::from_sample(v);
                    }
                    pos += 1;
                }

                if reached_end {
                    shared.finished.store(true, Ordering::Relaxed);
                    shared
                        .stream_pos_frame
                        .store(total_frames, Ordering::Relaxed);
                } else {
                    if pos >= total_frames && !loop_mode {
                        shared.finished.store(true, Ordering::Relaxed);
                    }
                    shared.stream_pos_frame.store(pos, Ordering::Relaxed);
                }
                shared
                    .live_peak_bits
                    .store(block_peak.to_bits(), Ordering::Relaxed);
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("Failed to build output stream: {e}"))
}
