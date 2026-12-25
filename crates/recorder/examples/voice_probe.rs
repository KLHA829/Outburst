//! Shows what the voice listener hears. Audio is only kept if you name a WAV,
//! which gets all sources mixed.
//!
//!   cargo run -p outburst-recorder --example voice_probe -- [app.exe|-] [seconds] [mic|nomic] [out.wav]
use std::time::Duration;

use outburst_recorder::voice::{VoiceCapture, VOICE_RATE};
use outburst_recorder::{AudioApp, Settings};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, default: &str| args.get(i).cloned().unwrap_or_else(|| default.into());
    let exe = arg(0, "Discord.exe");
    let secs: u64 = arg(1, "10").parse()?;
    let settings = Settings {
        voice_app: (exe != "-").then(|| AudioApp { name: exe.trim_end_matches(".exe").into(), exe }),
        ..Settings::default()
    };
    let mut sources = settings.voice_sources();
    if arg(2, "mic") == "nomic" {
        sources.retain(|s| s.title() != "Microphone");
    }

    let capture = VoiceCapture::start(sources)?;
    let rings = capture.rings();
    let (mut heard, mut at) = (Vec::new(), 0);
    for tick in 1..=secs * 4 {
        std::thread::sleep(Duration::from_millis(250));
        let r = rings.lock().unwrap();
        let end = r[0].written();
        let (mut mix, mut one) = (vec![0.0f32; (end - at) as usize], vec![0.0; (end - at) as usize]);
        for ring in r.iter() {
            anyhow::ensure!(ring.read(end, &mut one), "fell behind the ring buffer");
            mix.iter_mut().zip(&one).for_each(|(m, x)| *m += x);
        }
        at = end;
        drop(r);
        heard.extend(mix);
        if tick % 4 == 0 {
            for l in capture.levels() {
                print!("{} {} {:.4}   ", l.title, if l.live { "live" } else { "waiting" }, l.level);
            }
            println!("{at} samples");
        }
    }
    drop(capture);

    if let Some(path) = args.get(3) {
        let bytes = heard.len() as u32 * 4;
        let mut wav = Vec::with_capacity(44 + bytes as usize);
        wav.extend(b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(3u16.to_le_bytes()); // float
        wav.extend(1u16.to_le_bytes());
        wav.extend(VOICE_RATE.to_le_bytes());
        wav.extend((VOICE_RATE * 4).to_le_bytes());
        wav.extend(4u16.to_le_bytes());
        wav.extend(32u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        for s in heard {
            wav.extend(s.to_le_bytes());
        }
        std::fs::write(path, wav)?;
        println!("wrote {path}");
    }
    Ok(())
}
