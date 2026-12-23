//! What a program is playing, as bars that move with it. Only listens while they are on the screen.

use std::f32::consts::PI;

pub const BARS: usize = 16;
const SIZE: usize = 2048;
const RATE: f32 = 44100.0;

/// In place, for a power of two
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (sin, cos) = (-2.0 * PI / len as f32).sin_cos();
        for start in (0..n).step_by(len) {
            let (mut c, mut s) = (1.0f32, 0.0f32);
            for k in start..start + len / 2 {
                let o = k + len / 2;
                let (r, i) = (re[o] * c - im[o] * s, re[o] * s + im[o] * c);
                (re[o], im[o]) = (re[k] - r, im[k] - i);
                (re[k], im[k]) = (re[k] + r, im[k] + i);
                (c, s) = (c * cos - s * sin, c * sin + s * cos);
            }
        }
        len *= 2;
    }
}

/// From low to high, each 0 to 1. Ears tell pitches and loudness apart by how many times more, not by how much more.
fn bars(sound: &[f32]) -> [f32; BARS] {
    let n = sound.len();
    let mut re: Vec<f32> = sound.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos())).collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let edge = |i: usize| 45.0 * (12000.0f32 / 45.0).powf(i as f32 / BARS as f32) * n as f32 / RATE;
    std::array::from_fn(|b| {
        let from = edge(b).round().max(1.0) as usize;
        let to = (edge(b + 1).round() as usize).max(from + 1).min(n / 2);
        let most = (from..to).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) * 4.0 / n as f32;
        // High notes are quieter in nearly all music
        let db = 20.0 * most.max(1e-6).log10() + b as f32 * 1.1;
        ((db + 60.0) / 64.0).clamp(0.0, 1.0)
    })
}

#[cfg(windows)]
pub use listen::Wave;

/// To try the dance where nothing can play, as on a computer without a sound device
pub fn pretend() -> bool {
    static YES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *YES.get_or_init(|| std::env::var("LOWDOCK_DANCE").is_ok())
}

/// A drum twice a second with some notes over it, from `at` in samples
fn tune(at: usize, out: &mut [f32]) {
    for (i, v) in out.iter_mut().enumerate() {
        let t = (at + i) as f32 / RATE;
        let note = |hz: f32, loud: f32| (2.0 * PI * hz * t).sin() * loud;
        *v = note(70.0, 0.6 * (1.0 - (t * 2.0).fract() * 3.0).max(0.0)) + note([440.0, 660.0, 550.0, 880.0][(t * 4.0) as usize % 4], 0.1) + note(5000.0, 0.03 * (1.0 - (t * 8.0).fract()));
    }
}

#[cfg(windows)]
mod listen {
    use super::*;
    use std::{
        mem::ManuallyDrop,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
            mpsc::{Sender, channel},
        },
        time::Duration,
    };
    use windows::{
        Win32::{
            Media::Audio::*,
            System::{Com::StructuredStorage::*, Com::*, Variant::VT_BLOB},
        },
        core::*,
    };

    /// Listens for as long as there is one
    pub struct Wave {
        pub now: Arc<Mutex<[f32; BARS]>>,
        stop: Arc<AtomicBool>,
    }

    impl Drop for Wave {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Ready(Sender<()>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
        fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
            let _ = self.0.send(());
            Ok(())
        }
    }

    /// Only what this process and those it started play. Windows has that since 2020.
    fn of_process(pid: u32) -> Result<IAudioClient> {
        unsafe {
            let mut params = AUDIOCLIENT_ACTIVATION_PARAMS { ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, ..Default::default() };
            params.Anonymous.ProcessLoopbackParams = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE };
            // It only points at the above, so Windows mustn't free it
            let mut v = ManuallyDrop::new(PROPVARIANT::default());
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob = BLOB { cbSize: size_of_val(&params) as u32, pBlobData: &mut params as *mut _ as *mut u8 };
            let (send, ready) = channel();
            let handler: IActivateAudioInterfaceCompletionHandler = Ready(send).into();
            let going = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*v as *const _), &handler)?;
            // Its own memory has to last until this is done, so there is no giving up on it
            let _ = ready.recv();
            let (mut how, mut what) = (HRESULT(0), None);
            going.GetActivateResult(&mut how, &mut what)?;
            how.ok()?;
            what.ok_or_else(Error::empty)?.cast()
        }
    }

    fn of_everything() -> Result<IAudioClient> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
        }
    }

    fn begin(client: IAudioClient) -> Result<(IAudioClient, IAudioCaptureClient)> {
        let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
        unsafe {
            let how = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 2_000_000, 0, &format, None)?;
            let sound: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok((client, sound))
        }
    }

    fn follow(pid: Option<u32>, stop: &AtomicBool, out: &Mutex<[f32; BARS]>) -> Result<()> {
        if pretend() {
            let (mut sound, mut at) = (vec![0.0; SIZE], 0);
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(30));
                at += (RATE * 0.03) as usize;
                tune(at, &mut sound);
                *out.lock().unwrap() = bars(&sound);
            }
            return Ok(());
        }
        let one = pid.ok_or_else(Error::empty).and_then(of_process).and_then(begin);
        let (client, sound) = one.or_else(|_| of_everything().and_then(begin))?;
        let mut last = [0.0f32; SIZE];
        let mut shown = [0.0f32; BARS];
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(30));
            let mut heard = 0;
            unsafe {
                while sound.GetNextPacketSize()? > 0 {
                    let (mut data, mut n, mut flags) = (std::ptr::null_mut(), 0, 0);
                    sound.GetBuffer(&mut data, &mut n, &mut flags, None, None)?;
                    let n = n as usize;
                    let quiet = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                    let k = n.min(SIZE);
                    last.copy_within(k.., 0);
                    for i in 0..k {
                        let at = (data as *const [i16; 2]).wrapping_add(n - k + i);
                        last[SIZE - k + i] = if quiet { 0.0 } else { (*at).iter().map(|v| *v as f32).sum::<f32>() / 65536.0 };
                    }
                    sound.ReleaseBuffer(n as u32)?;
                    heard += n;
                }
            }
            // Nothing at all comes while nothing plays
            let new = if heard > 0 { bars(&last) } else { [0.0; BARS] };
            for (s, n) in shown.iter_mut().zip(new) {
                *s = if n > *s { *s + (n - *s) * 0.75 } else { (*s - 0.055).max(n) };
            }
            *out.lock().unwrap() = shown;
        }
        let _ = unsafe { client.Stop() };
        Ok(())
    }

    impl Wave {
        /// What a process plays, or everything if that can't be told apart
        pub fn of(pid: Option<u32>) -> Self {
            let (now, stop) = (Arc::new(Mutex::new([0.0; BARS])), Arc::new(AtomicBool::new(false)));
            let (out, end) = (now.clone(), stop.clone());
            std::thread::spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let _ = follow(pid, &end, &out);
                *out.lock().unwrap() = [0.0; BARS];
                CoUninitialize();
            });
            Self { now, stop }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, loud: f32) -> Vec<f32> {
        (0..SIZE).map(|i| (2.0 * PI * hz * i as f32 / RATE).sin() * loud).collect()
    }

    fn highest(b: [f32; BARS]) -> usize {
        (0..BARS).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap()
    }

    #[test]
    fn low_is_left_and_high_is_right() {
        let at: Vec<usize> = [60.0, 250.0, 1000.0, 4000.0, 10000.0].map(|hz| highest(bars(&tone(hz, 0.3)))).to_vec();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
        assert!(at[0] <= 1 && at[4] >= BARS - 2, "{at:?}");
    }

    #[test]
    fn louder_is_higher_and_silence_is_flat() {
        let of = |loud| bars(&tone(1000.0, loud)).into_iter().fold(0.0, f32::max);
        assert!(of(0.02) < of(0.2) && of(0.2) < of(0.9), "{} {} {}", of(0.02), of(0.2), of(0.9));
        assert_eq!(bars(&vec![0.0; SIZE]), [0.0; BARS]);
        assert!(bars(&vec![1.0; SIZE]).iter().all(|v| (0.0..=1.0).contains(v)));
    }

    /// Plays a quiet tone from another program, and hears that and not this one: HEAR=pid, or everything
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn say_heard() {
        let w = Wave::of(std::env::var("HEAR").ok().and_then(|p| p.parse().ok()));
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            println!("heard: {}", w.now.lock().unwrap().map(|v| format!("{:.1}", v)).join(" "));
        }
    }
}
