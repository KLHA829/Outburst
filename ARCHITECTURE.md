# Architecture

How Outburst records, listens and saves. The recorder is Hindsight's design;
the voice part is new here.

## From a laugh to a clip

```mermaid
flowchart LR
    Mic["Microphone"] -->|"WASAPI"| R1["16 kHz mono ring, 5 s"]
    App["Discord"] -->|"WASAPI process loopback"| R2["16 kHz mono ring, 5 s"]
    R1 --> Y["Sound model, every 0.48 s"]
    R2 --> Y
    Y -->|"5 scores per source"| T["Smooth each source, take the highest"]
    T -->|"Below threshold"| T
    T -->|"Peak"| W["Wait 5 s, or until it stops"]
    W --> S["save_event_clip"]
    S --> C["Cooldown 30 s"]
    C --> T

    Screen["Screen"] -->|"D3D11 texture"| E["NVENC / AMF / Media Foundation"]
    E -->|"Encoded packets"| B["RAM replay buffer"]
    B --> S
    Key["Hotkey"] --> B
    F -->|"Rated, used or deleted"| L["Threshold per sound"]
    L --> T
    S --> F["MP4, no re-encode"]
```

## Two processes, one exe

| Process | Runs | Does |
|---|---|---|
| `outburst.exe` | Always, in the tray | Capture, encoding, replay buffer, hotkeys, voice detection |
| `outburst.exe --ui` | While the window is open | Library, player, settings, Voice page |

They talk over a local named pipe ([`app/src/ipc.rs`](app/src/ipc.rs)). Closing
the window frees the browser engine and leaves recording running.

## Where things are

| Path | Contents |
|---|---|
| [`crates/capture`](crates/capture) | Desktop Duplication and Windows Graphics Capture |
| [`crates/encode`](crates/encode) | GPU colour conversion, video and AAC encoding, MP4 writing |
| [`crates/recorder`](crates/recorder) | Pipeline, audio capture, replay buffer, hotkeys, popup, settings |
| [`crates/recorder/src/voice/capture.rs`](crates/recorder/src/voice/capture.rs) | Voice sources, resampling, ring buffers, levels |
| [`crates/recorder/src/voice/classify.rs`](crates/recorder/src/voice/classify.rs) | ONNX Runtime, the sound model and the detector thread |
| [`crates/recorder/src/voice/trigger.rs`](crates/recorder/src/voice/trigger.rs) | Threshold, delay and cooldown, with no audio or clock in it |
| [`crates/recorder/src/voice/tune.rs`](crates/recorder/src/voice/tune.rs) | Fits one sound's threshold to the user's examples |
| [`app/src/moments.rs`](app/src/moments.rs) | Where the moment is in each clip, and what to review after a game |
| [`app/src/games.rs`](app/src/games.rs) | What counts as a game, and turning things on and off with it |
| [`app/src/discord.rs`](app/src/discord.rs) | The user's webhook: keeping it, posting, taking back |
| [`app/src/learn.rs`](app/src/learn.rs) | Remembers what happened to each voice clip |
| [`app`](app) | Tray app, IPC, library, trimming, export |
| [`ui`](ui) | Plain HTML, CSS and JavaScript |

## Decisions

- **Score sources separately.** Mixing first let one person's speech hide
  another's laugh: 15 of 40 laughs caught, against 27 of 40 scored apart.
- **Smooth each source on its own.** Two short noises from two people don't add
  up to one peak.
- **Learn thresholds, not the model.** A few clips are enough to move one number
  per sound; retraining would need far more, and stored audio. It's worked out
  from the examples each time, so it can't drift and can be undone.
- **Ask after the game, not during it.** The recorder waits for the game's
  process to end and for no other game or fullscreen app to be in front, then starts a small
  window that closes itself.
- **Remember what the game turned on.** It's in the settings file, so a crash
  mid-game can't leave the microphone on after the next start.
- **Use Windows' own list of games.** It needs no list to maintain here, and
  only reads the process path, which anti-cheat allows.
- **Keep the webhook out of the settings.** People paste settings into bug
  reports, and whoever has the webhook can post to the channel.
- **Delete one step late.** The review carries out each decision with the next
  one, so there's an undo instead of a question every time.
- **Open audio a second time.** The listener has its own streams, so it works
  while recording is paused and can't hold up the recorder.
- **One low-priority thread.** ONNX Runtime gets a single thread and no pool,
  and silent sources are skipped.
- **Load ONNX Runtime at run time.** If its DLL or the model is missing, the
  Voice page says so and recording still works.
- **Reuse the save path.** Voice clips go through the same `save_event_clip` as
  the CS2, Dota 2 and League clips: no sound, no popup.
- **No servers.** Sharing goes through Discord with the user's own webhook, and
  problems go to GitHub. There is nothing to run, pay for or leak.
- **English text is the translation key.** A string without a translation shows
  in English instead of breaking the page.

## Known gaps

- HDR displays are recorded as SDR without tone mapping.
- The replay buffer is in RAM only, so long clips cost memory.
- AMD and Intel encoding comes from Hindsight; I have only run this on NVIDIA.
- Voice detection has not been measured on real calls.
