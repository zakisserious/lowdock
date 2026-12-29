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

/// How much there is of each part of the sound, from low to high, as it is and not in decibels: those make a drum
/// hardly any higher than what plays along with it. What was heard last counts most, so that a beat shows at once.
fn parts(sound: &[f32]) -> [f32; BARS] {
    let n = sound.len();
    let mut re: Vec<f32> = sound.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (2.0 * PI * (i as f32 / n as f32).powi(2)).cos())).collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let hz = |i: usize| 45.0 * (12000.0f32 / 45.0).powf(i as f32 / BARS as f32);
    std::array::from_fn(|b| {
        let from = (hz(b) * n as f32 / RATE).round().max(1.0) as usize;
        let to = ((hz(b + 1) * n as f32 / RATE).round() as usize).max(from + 1).min(n / 2);
        let most = (from..to).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) * 4.0 / n as f32;
        // High notes are quieter in nearly all music
        most * (hz(b) / 45.0).powf(0.6)
    })
}

/// Makes bars of that the way cava does (github.com/karlstav/cava, MIT): how loud the music is set doesn't matter, as
/// it gets used to that, and what goes up at once comes down faster and faster.
struct Ear {
    sense: f32,
    /// Still finding out how loud it is
    new: bool,
    peak: [f32; BARS],
    fall: [f32; BARS],
    before: [f32; BARS],
    kept: [f32; BARS],
}

impl Ear {
    fn new() -> Self {
        Self { sense: 1.0, new: true, peak: [0.0; BARS], fall: [0.0; BARS], before: [0.0; BARS], kept: [0.0; BARS] }
    }

    /// `time` is since the last, in seconds
    fn hear(&mut self, parts: &[f32; BARS], time: f32) -> [f32; BARS] {
        /// How much of the last one stays. Little, or it would come after the beat
        const STAYS: f32 = 0.35;
        let frames = (time * 60.0).clamp(0.2, 6.0);
        let stays = STAYS.powf(frames);
        let mut over = false;
        let out = std::array::from_fn(|i| {
            let mut v = parts[i] * self.sense;
            if v < self.before[i] {
                self.fall[i] += 0.028 * frames;
                v = v.max(self.peak[i] * (1.0 - self.fall[i].powi(2) * 1.54 / STAYS)).max(0.0);
            } else {
                (self.peak[i], self.fall[i]) = (v, 0.0);
            }
            self.before[i] = v;
            self.kept[i] = self.kept[i] * stays + v * (1.0 - stays);
            over |= self.kept[i] > 1.0;
            self.kept[i].min(1.0)
        });
        if over {
            self.sense *= 0.98f32.powf(frames);
            self.new = false;
        } else if parts.iter().any(|p| *p > 0.0005) {
            self.sense = (self.sense * if self.new { 1.1f32 } else { 1.001 }.powf(frames)).min(400.0);
        }
        out
    }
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
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{
            Media::Audio::*,
            System::{Com::StructuredStorage::*, Com::*, Variant::VT_BLOB},
        },
        core::*,
    };

    /// Windows' timers go in steps of 15.6 ms
    const EVERY: Duration = Duration::from_millis(15);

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
            let (mut sound, mut ear, since) = (vec![0.0; SIZE], Ear::new(), Instant::now());
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(EVERY);
                tune((since.elapsed().as_secs_f32() * RATE) as usize, &mut sound);
                *out.lock().unwrap() = ear.hear(&parts(&sound), EVERY.as_secs_f32());
            }
            return Ok(());
        }
        let one = pid.ok_or_else(Error::empty).and_then(of_process).and_then(begin);
        let (client, sound) = one.or_else(|_| of_everything().and_then(begin))?;
        let mut last = [0.0f32; SIZE];
        let (mut ear, mut then, mut quiet_for) = (Ear::new(), Instant::now(), 0);
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(EVERY);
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
            if heard > 0 {
                quiet_for = 0;
            } else {
                quiet_for += 1;
            }
            // It comes in lots, and now and then one is a little late
            let new = if quiet_for < 4 { parts(&last) } else { [0.0; BARS] };
            let time = std::mem::replace(&mut then, Instant::now()).elapsed().as_secs_f32();
            *out.lock().unwrap() = ear.hear(&new, time);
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
        let at: Vec<usize> = [60.0, 250.0, 1000.0, 4000.0, 10000.0].map(|hz| highest(parts(&tone(hz, 0.3)))).to_vec();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
        assert!(at[0] <= 1 && at[4] >= BARS - 2, "{at:?}");
    }

    #[test]
    fn louder_is_higher_and_silence_is_flat() {
        let of = |loud| parts(&tone(1000.0, loud)).into_iter().fold(0.0, f32::max);
        assert!(of(0.02) < of(0.2) && of(0.2) < of(0.9), "{} {} {}", of(0.02), of(0.2), of(0.9));
        assert_eq!(parts(&vec![0.0; SIZE]), [0.0; BARS]);
    }

    /// A song: a drum twice a second over a bass that goes on, with notes and a hiss, as loud as songs are made
    fn song(at: usize, loud: f32) -> Vec<f32> {
        let mut noise = 7u32;
        (at..at + SIZE)
            .map(|i| {
                let t = i as f32 / RATE;
                let beat = (t * 2.0).fract() / 2.0;
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                let hiss = (noise >> 16) as f32 / 65536.0 - 0.5;
                let note = |hz: f32, loud: f32| (2.0 * PI * hz * t).sin() * loud;
                // As loud as it goes, the way songs are made: all of it pressed against the top
                let bass = [49.0, 49.0, 58.0, 65.0][(t * 2.0) as usize % 4];
                let sum = note(55.0, 0.9 * (-beat * 16.0).exp()) + note(bass, 0.45) + note(bass * 2.0, 0.3) + note(330.0, 0.2) + note(440.0, 0.2) + note(660.0, 0.15) + hiss * 0.5 * (-(t * 4.0).fract() * 5.0).exp();
                loud * (sum * 1.6).tanh() * 0.9
            })
            .collect()
    }

    /// How high the middle of the dock gets on a beat, how low it is before one, and after how many milliseconds a
    /// beat is halfway up
    fn dances(loud: f32, draws: f32) -> (f32, f32, f32) {
        let (mut ear, mut dance) = (Ear::new(), crate::dance::Dance::on());
        let (mut now, mut heard, mut drawn) = ([0.0; BARS], 0.0, 0.0);
        let mut seen = Vec::new();
        for ms in 0..12000 {
            let t = ms as f32 / 1000.0;
            if t - heard >= 0.0156 {
                now = ear.hear(&parts(&song((t * RATE) as usize, loud)), t - heard);
                heard = t;
            }
            if t - drawn >= draws {
                dance.hear(&now, t - drawn);
                dance.go(t - drawn);
                drawn = t;
            }
            seen.push(dance.at(0.5));
        }
        // The sound that is heard at `t` begins there, and the last of it is only just now
        let early = SIZE as f32 / RATE * 1000.0;
        let (mut high, mut low, mut late) = (0.0, 0.0, 0.0);
        for beat in 16..23 {
            let from = (beat as f32 * 500.0 - early) as usize;
            let (l, h) = (seen[from], seen[from..from + 250].iter().copied().fold(0.0, f32::max));
            late += seen[from..].iter().position(|v| *v > (l + h) / 2.0).unwrap() as f32 / 7.0;
            (high, low) = (high + h / 7.0, low + l / 7.0);
        }
        (high, low, late)
    }

    #[test]
    fn the_dock_jumps_on_every_beat_however_loud_it_is() {
        for loud in [1.0, 0.05] {
            for draws in [0.0156, 0.0312] {
                let (high, low, late) = dances(loud, draws);
                println!("dances: loud {loud}, every {draws}: up to {high:.2} from {low:.2}, halfway after {late:.0} ms");
                assert!(high > 0.9 && low < high * 0.3 && late < 75.0, "loud {loud}: {high} {low} {late}");
                
            }
        }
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
