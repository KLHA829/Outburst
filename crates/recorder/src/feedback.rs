//! Clip-saved feedback (a short two-tone chime, audible over fullscreen games
//! without any overlay) and naming clips after the foreground game.

use std::sync::OnceLock;

use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};

fn chime_wav() -> &'static [u8] {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| {
        let rate = 44_100u32;
        let mut samples: Vec<i16> = Vec::new();
        for (freq, ms) in [(880.0f32, 70), (1318.5, 110)] {
            let n = rate * ms / 1000;
            for i in 0..n {
                let t = i as f32 / rate as f32;
                // Short attack/release to avoid clicks.
                let env = (i as f32 / 200.0).min(1.0) * ((n - i) as f32 / 400.0).min(1.0);
                samples.push((f32::sin(t * freq * std::f32::consts::TAU) * env * 0.22 * i16::MAX as f32) as i16);
            }
        }
        let data_len = samples.len() as u32 * 2;
        let mut w = Vec::with_capacity(44 + data_len as usize);
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data_len).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&1u16.to_le_bytes()); // mono
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            w.extend_from_slice(&s.to_le_bytes());
        }
        w
    })
}

pub fn play_chime() {
    unsafe {
        let _ = PlaySoundW(PCWSTR(chime_wav().as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// A running program. Holding on to it means its ID can't go to another one.
/// Only asks Windows for the little that games with anti-cheat allow too.
pub struct Program(windows::Win32::Foundation::HANDLE);

// A process handle works from any thread.
unsafe impl Send for Program {}

impl Program {
    pub fn open(pid: u32) -> Option<Self> {
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(Self) }
    }

    pub fn path(&self) -> Option<String> {
        use windows::Win32::System::Threading::{QueryFullProcessImageNameW, PROCESS_NAME_WIN32};
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        unsafe { QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    pub fn running(&self) -> bool {
        const STILL_ACTIVE: u32 = 259;
        let mut code = 0;
        unsafe { windows::Win32::System::Threading::GetExitCodeProcess(self.0, &mut code).is_ok() && code == STILL_ACTIVE }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// True for our own UI process (same exe, `--ui`).
fn is_outburst_process(pid: u32) -> bool {
    let me = std::env::current_exe().ok();
    me.is_some() && Program::open(pid).and_then(|p| p.path()).map(std::path::PathBuf::from) == me
}

/// Process of the window in front, unless it's ours.
pub fn front_process() -> Option<u32> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    (pid != 0 && !is_outburst_process(pid)).then_some(pid)
}

/// Process in front of the user, if it fills a whole screen like a game does.
pub fn fullscreen_app() -> Option<u32> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowRect};
    unsafe {
        let hwnd = GetForegroundWindow();
        let (mut pid, mut r) = (0, RECT::default());
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        GetWindowRect(hwnd, &mut r).ok()?;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if pid == 0 || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return None;
        }
        let m = mi.rcMonitor;
        if r.left > m.left || r.top > m.top || r.right < m.right || r.bottom < m.bottom {
            return None;
        }
        // The desktop itself is as big as the screen.
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        let desktop = ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&class[..n]).as_str());
        (!desktop && !is_outburst_process(pid)).then_some(pid)
    }
}

/// Title of the foreground window, cleaned for use in a filename.
pub fn foreground_title() -> String {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() || is_outburst_process(pid) {
            return "Desktop".into();
        }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut buf) as usize;
        let title = String::from_utf16_lossy(&buf[..n]);
        let clean: String = title
            .chars()
            .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let clean: String = clean.chars().take(60).collect();
        let clean = clean.trim_end_matches('.').trim().to_string();
        if clean.is_empty() || clean == "Program Manager" { "Desktop".into() } else { clean }
    }
}
