//! Turns recording and voice clips on when a game starts and off again when it
//! closes, so nobody has to remember and the microphone is closed in between.
//!
//! What counts as a game comes from the list Windows keeps for its own Game
//! Bar, the usual game folders, and whatever the user adds.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use outburst_recorder::{front_process, fullscreen_app, AutoOn, Program, Recorder, Settings};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const CHECK: Duration = Duration::from_secs(2);
/// Launchers hand over to the real game, and some games restart themselves.
/// Also lets a clip that's still waiting for its end be saved.
const PATIENCE: u32 = 8;
/// Folders where stores put games. Programs in them can be tools, so those only
/// count in full screen.
const FOLDERS: [&str; 5] = [r"\steamapps\common\", r"\epic games\", r"\riot games\", r"\xboxgames\", r"\gog galaxy\games\"];
/// In those folders or on Windows' list, but not games.
const NOT_GAMES: [&str; 12] = [
    "epicgameslauncher.exe", "riotclientservices.exe", "riot client.exe", "riotclientux.exe", "wallpaper32.exe", "wallpaper64.exe",
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vlc.exe",
];
/// Runs many programs, so only the exact file on Windows' list counts.
const SHARED: [&str; 2] = ["javaw.exe", "java.exe"];

fn file(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Lower-case paths of the games Windows has seen on this PC.
fn known_to_windows() -> Vec<String> {
    let Ok(all) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"System\GameConfigStore\Children") else { return Vec::new() };
    all.enum_keys()
        .flatten()
        .filter_map(|k| all.open_subkey(k).ok()?.get_value::<String, _>("MatchedExeFullPath").ok())
        .map(|p| p.to_lowercase())
        .filter(|p| !p.is_empty())
        .collect()
}

fn is_game(path: &str, fullscreen: bool, known: &[String], added: &[String]) -> bool {
    let path = path.to_lowercase();
    let exe = file(&path);
    if added.iter().any(|a| a.eq_ignore_ascii_case(exe)) {
        return true;
    }
    if NOT_GAMES.contains(&exe) {
        return false;
    }
    // By name too, because some games move to a new folder with every update.
    known.iter().any(|k| *k == path || (file(k) == exe && !SHARED.contains(&exe))) || (fullscreen && FOLDERS.iter().any(|f| path.contains(f)))
}

/// The game in front of the user, if it is one.
pub fn in_front(s: &Settings) -> Option<u32> {
    // The answer for the last program, since this is asked all the time.
    static LAST: Mutex<Option<(u32, bool, Vec<String>, bool)>> = Mutex::new(None);
    let pid = front_process()?;
    let fullscreen = fullscreen_app() == Some(pid);
    let added: Vec<String> = s.games.iter().map(|g| g.exe.clone()).collect();
    let mut last = LAST.lock().unwrap();
    if let Some((p, f, a, game)) = &*last {
        if (*p, *f) == (pid, fullscreen) && *a == added {
            return game.then_some(pid);
        }
    }
    let path = Program::open(pid)?.path()?;
    let game = is_game(&path, fullscreen, &known_to_windows(), &added);
    *last = Some((pid, fullscreen, added, game));
    game.then_some(pid)
}

/// Whether the user is in a game or anything else that fills the screen.
pub fn busy(s: &Settings) -> bool {
    fullscreen_app().is_some() || in_front(s).is_some()
}

/// What to change for a game that starts, or `None` if it's all on already.
fn starting(s: &Settings) -> Option<Settings> {
    let auto_on = AutoOn { recording: !s.enabled, voice: !s.voice_enabled };
    (auto_on != AutoOn::default()).then(|| Settings { enabled: true, voice_enabled: true, auto_on, ..s.clone() })
}

/// Undoes only what `starting` turned on and the user hasn't touched since.
pub fn ended(s: &Settings) -> Option<Settings> {
    (s.auto_on != AutoOn::default()).then(|| Settings {
        enabled: s.enabled && !s.auto_on.recording,
        voice_enabled: s.voice_enabled && !s.auto_on.voice,
        auto_on: AutoOn::default(),
        ..s.clone()
    })
}

/// `apply` saves the settings and brings everything in line with them.
pub fn watch(rec: Arc<Recorder>, apply: impl Fn(Settings) + Send + 'static) {
    std::thread::spawn(move || {
        let mut playing: Option<Program> = None;
        let mut gone = 0;
        loop {
            std::thread::sleep(CHECK);
            let s = rec.settings();
            if playing.as_ref().is_some_and(Program::running) {
                gone = 0;
                continue;
            }
            if let Some(pid) = in_front(&s).filter(|_| s.auto_game) {
                // Also when one game follows another: it all just stays on.
                if playing.is_none() {
                    if let Some(new) = starting(&s) {
                        log::info!("a game started: recording and listening");
                        apply(new);
                        rec.announce_recording();
                    }
                }
                playing = Program::open(pid);
                gone = 0;
            } else if playing.is_some() {
                gone += 1;
                if gone >= PATIENCE {
                    playing = None;
                    gone = 0;
                    if let Some(new) = ended(&s) {
                        log::info!("the game is over: back to how it was");
                        apply(new);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_game_from_a_program() {
        let known = [r"c:\riot games\valorant\live\valorant-win64-shipping.exe", r"c:\roblox\version-1\robloxplayerbeta.exe", r"c:\lunar\bin\javaw.exe"].map(String::from);
        let game = |path, full| is_game(path, full, &known, &["mygame.exe".into()]);
        assert!(game(r"C:\Riot Games\VALORANT\live\VALORANT-Win64-Shipping.exe", false), "in a window too");
        assert!(game(r"C:\Roblox\version-2\RobloxPlayerBeta.exe", false), "after an update");
        assert!(game(r"C:\lunar\bin\javaw.exe", false));
        assert!(!game(r"C:\tools\javaw.exe", true), "some other Java program");
        assert!(game(r"D:\SteamLibrary\steamapps\common\New Game\new.exe", true));
        assert!(!game(r"D:\SteamLibrary\steamapps\common\Blender\blender.exe", false));
        assert!(!game(r"C:\Program Files\Google\Chrome\Application\chrome.exe", true), "a film");
        assert!(!game(r"C:\Program Files (x86)\Epic Games\Launcher\EpicGamesLauncher.exe", true));
        assert!(game(r"E:\odd\MyGame.exe", false), "added by hand");
    }

    fn settings(enabled: bool, voice_enabled: bool) -> Settings {
        Settings { enabled, voice_enabled, ..Settings::default() }
    }

    #[test]
    fn puts_things_back_as_they_were() {
        for (rec, voice) in [(false, false), (true, false), (false, true)] {
            let on = starting(&settings(rec, voice)).unwrap();
            assert!(on.enabled && on.voice_enabled);
            assert_eq!(ended(&on).unwrap(), settings(rec, voice));
        }
        assert_eq!(starting(&settings(true, true)), None);
        assert_eq!(ended(&settings(true, true)), None, "it was on before the game");
    }

    #[test]
    fn leaves_alone_what_the_user_changed_meanwhile() {
        let mut on = starting(&settings(false, false)).unwrap();
        // Paused, then resumed by hand: it's the user's now.
        on.auto_on.recording = false;
        let after = ended(&on).unwrap();
        assert!(after.enabled && !after.voice_enabled);
    }
}
