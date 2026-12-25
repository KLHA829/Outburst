<p align="center">
  <img src="app/icons/128x128@2x.png" width="112" alt="Outburst" />
</p>

<h1 align="center">Outburst</h1>

<p align="center">
  <b>You laugh. It clips.</b><br />
  Instant replay for Windows that saves a clip by itself when you or your friends laugh, cheer, shout or scream.
</p>

<p align="center">
  <a href="https://github.com/KLHA829/Outburst/releases/latest"><b>Download</b></a> ·
  <a href="#廣東話快速上手">廣東話</a> ·
  <a href="PRIVACY.md">Privacy</a> ·
  <a href="https://github.com/KLHA829/Outburst/issues/new/choose">Report a problem</a>
</p>

<p align="center">
  <img src="docs/img/voice.webp" width="820" alt="The Voice page: live levels for the microphone and the voice app, and a confidence bar for each sound" />
</p>

- **Listens on your PC.** A small sound model scores your microphone and Discord on your own CPU. Voice audio is never uploaded and never written to disk.
- **Learns what you like.** Keep, delete or rate clips and each sound gets its own sensitivity.
- **Out of the way.** Starts with your game, and offers the best moments once you close it.
- **Free, no account, no telemetry.** Free for noncommercial use.

> **Unofficial fork.** Outburst is built on [Hindsight](https://github.com/TheOriUHD/hindsight) by TheOriUHD, who made the recorder, replay buffer and player. It is not affiliated with or endorsed by the original author.

## Install

You need Windows 10 2004 or later (64-bit) and a GPU with a hardware video encoder.

1. Download `Outburst_…_x64-setup.exe` from [Releases](https://github.com/KLHA829/Outburst/releases/latest) and run it. It installs for your user only.
2. The installer isn't signed, so Windows may say it protected your PC. If you got it from this page, choose **More info**, then **Run anyway**. `SHA256SUMS.txt` lets you check the file first with `Get-FileHash`.
3. Press **Voice auto clip** in the sidebar, then pick your microphone and voice app on the **Voice** page.

This is an early version. I have only run it on an NVIDIA card; AMD and Intel
encoding comes from Hindsight and needs testers. It doesn't update itself, so
check Releases for new versions.

### 廣東話快速上手

1. 去 [Releases](https://github.com/KLHA829/Outburst/releases/latest) 下載 `Outburst_…_x64-setup.exe`，撳兩下安裝。
2. 安裝檔冇數碼簽署，Windows 可能會彈「Windows 已保護您的電腦」。確定係喺呢頁下載嘅話，撳 **其他資訊**，再撳 **仍要執行**。
3. 開程式，去 **設定 → 一般 → 語言** 揀「繁體中文」。即刻轉，唔使重開。
4. 撳左下角嘅 **語音自動剪輯**，錄影同監聽會一齊開。之後有人笑，就會自動儲低之前 20 秒同之後 5 秒。
5. 去 **語音** 頁揀返你隻咪同 Discord。講兩句嘢，兩張卡都見到「運作正常」就得。
6. 漏咗好多？將 **靈敏度** 調高。儲得太密？調低佢。
7. 想佢自己學？喺 **語音** 頁將片段評做「值得剪輯」或者「不值得剪輯」。每種聲音有 3 個之後就會自動調整。
8. 打完機閂咗隻遊戲，右下角會彈張卡問你睇唔睇返今晚啲片段。`K` 留、`D` 刪、`P` 送去 Discord、`Z` 反悔。
9. 唔想次次自己開？去 **設定 → 自動剪輯** 開 **開遊戲時自動開啟**。開 game 就開始錄同聽，閂 game 就還原。
10. 想一鍵送去 Discord？喺 **設定** 嘅 **Discord 頻道** 撳 **連接**，貼上頻道嘅 Webhook 網址。之後睇片撳 `P` 就得。網址等同密碼，唔好俾人。
11. 想私訊俾朋友？撳 `C`，條片會壓好兼複製埋。撳 **開啟 Discord**，揀人，再撳 `Ctrl+V`。

<p align="center">
  <img src="docs/img/voice-zh.webp" width="820" alt="繁體中文介面嘅語音頁" />
</p>

**錄影暫停咗就唔會儲到任何片段。** 聲音只會喺你部機度分析，唔會上傳，亦唔會儲低。詳情見 [私隱說明](PRIVACY.md)。

## What Outburst adds to Hindsight

| Change | What it does | Where |
|---|---|---|
| **Voice clips** | Listens to the microphone and one voice app, saves a clip on a peak | [`crates/recorder/src/voice`](crates/recorder/src/voice), [`app/src/voice.rs`](app/src/voice.rs) |
| **Learns from you** | Adjusts the sensitivity of each sound from what you do with the clips | [`tune.rs`](crates/recorder/src/voice/tune.rs), [`app/src/learn.rs`](app/src/learn.rs) |
| **Review after a game** | Goes through the new clips full screen, one key each | [`ui/review.js`](ui/review.js), [`app/src/moments.rs`](app/src/moments.rs) |
| **Turns on with a game** | Recording and voice clips start with a game and go back to how they were after it | [`app/src/games.rs`](app/src/games.rs) |
| **Everyone laughing** | Marks clips where you and the call both reacted, and puts them first in the review | [`trigger.rs`](crates/recorder/src/voice/trigger.rs) |
| **One key to Discord** | Posts a clip to your own channel through a webhook | [`app/src/discord.rs`](app/src/discord.rs) |
| **Straight to the moment** | A clip opens 5 s before the laugh or kill, which is marked on the timeline | [`app/src/moments.rs`](app/src/moments.rs) |
| **One button** | **Voice auto clip** in the sidebar turns on listening and recording together | [`ui/voice.js`](ui/voice.js) |
| **Voice page** | Live levels, confidence bars, sensitivity, timing and recent voice clips | [`ui/voice.js`](ui/voice.js) |
| **繁體中文** | Whole interface, tray menu and popup; switches without a restart | [`ui/i18n.js`](ui/i18n.js), [`crates/recorder/src/lang.rs`](crates/recorder/src/lang.rs) |
| **No servers** | Share links, problem reports and update checks to Hindsight's servers are removed | [PRIVACY.md](PRIVACY.md) |

Everything else comes from Hindsight: GPU recording up to 240 fps, the RAM
replay buffer, hotkeys, auto clips for CS2, Dota 2 and League, trimming and
export presets. [Its README](https://github.com/TheOriUHD/hindsight#readme) covers those.

Outburst has its own app ID and folders, so both can be installed. Run one at a
time: they use the same hotkey.

## Build it yourself

You need Rust stable (MSVC) and the Visual Studio Build Tools.

```powershell
git clone https://github.com/KLHA829/Outburst.git
cd Outburst
powershell -ExecutionPolicy Bypass -File scripts\setup.ps1   # FFmpeg, libclang, ONNX Runtime, YAMNet
cargo build --release --locked -p outburst
.\target\release\outburst.exe
```

`setup.ps1` pins ONNX Runtime and the YAMNet model and checks their SHA-256.
Run the tests with `cargo test --locked -p outburst-recorder -p outburst --lib --bins`;
`vendor\ffmpeg\bin` has to be on `PATH` for that.

`scripts\release.ps1` builds the installer into `dist\`. It needs Node.js.

## Voice clips

Each source is scored on its own about twice a second, and the highest score
counts. When a score passes the threshold, the app waits for the moment to
finish, saves, then cools down so one team fight doesn't become five clips.

| Setting | Default | Notes |
|---|---|---|
| Before the moment | 20 s | Limited by the clip length in Settings |
| After the moment | 5 s | At least. If the laughing goes on, the clip waits for it: up to 20 s more, within the clip length |
| Cooldown | 30 s | Counted from the save |
| Sensitivity | 50% | A YAMNet score of 0.2 |
| Learn from my clips | On | See [below](#learning-from-your-clips) |
| Sounds | Laughter, cheering, shouting, screaming | Gasps are off: ordinary breathing sets them off |

### Turning on with a game

Off until you turn it on in **Settings → Auto clips**, because it opens the
microphone by itself. A popup tells you when it does. About 15 seconds after the
game closes, only what the game turned on goes off again. What you switch by
hand meanwhile stays as you left it.

A program counts as a game if Windows has listed it for its Game Bar, if it's
full screen in a Steam, Epic, Riot, Xbox or GOG folder, or if you add it. If a
game isn't noticed, start it and add it under **Other games**.

### Everyone laughing

When your microphone and the voice app both pass their line in the same moment,
the clip says so and moves up in the review. Wear headphones: if your speakers
play Discord into your microphone, one laugh looks like two.

### One key to Discord

Connect a channel in **Settings** with a webhook, which needs
permission to manage webhooks on that server. `P` then posts the clip, made to
fit Discord's 20 MB limit. The popup afterwards can take it back. Nothing is
posted without a key press or click.

For a direct message or group chat, press `C`: the clip is made to fit and
copied, and you paste it with `Ctrl+V`. You press send yourself because
webhooks only reach channels, and Discord
[forbids apps that act as your account](https://support.discord.com/hc/en-us/articles/115002192352-Automated-User-Accounts-Self-Bots).

### Review after a game

Close a game that has new clips and a small card appears in the
corner. It never shows during a game, doesn't take the keyboard and closes
after 15 seconds. The same review is at the top of the library.

| Key | Does |
|---|---|
| `K` | Keep |
| `D` | Delete, to the Recycle Bin |
| `P` | Post to your Discord channel, keep it and go on |
| `C` | Copy it for a direct message, keep it and go on |
| `Z` | Take back the last one |
| `Esc` | Leave; the rest can wait |

With more than 3 clips, the 3 strongest come first and the rest follow in
order. Strongest means how far a sound was over its line, how many kills,
whether everyone reacted, or that you pressed the hotkey yourself. It's a rule of thumb, not a judgement of
what's funny. Only the last session is offered, for up to 3 days.

A game in a window only brings up the card if it's
[recognised](#turning-on-with-a-game). Clips from others are still in the library's review.

### Learning from your clips

Your sensitivity is the starting point. Each sound then gets its own, once at
least 3 clips say something about it, and never more than 25 points away.

| What you do | What it learns | Weight |
|---|---|---|
| Rate a clip on the Voice page | Good or bad, as you say | 1 |
| Favourite, post to Discord, copy, trim, join or export it | Good | 0.8 |
| Keep it in the review | Good | 0.6 |
| Delete it within a week | Bad | 0.6 |
| Press the hotkey just after a sound that scored a bit too low | It missed one | 0.4 |
| Leave it alone | Nothing | |

I simulated users on ESC-50: they reacted to clips from half of the sounds, and
I measured on the other half. Averages of 400 random splits:

| Simulated user | Laughs caught | False clips |
|---|---|---|
| Crying baby nearby, deletes the bad clips | 70% → 62% | 60% → **44%** |
| Sensitivity set too low (25%), uses the hotkey | 48% → **57%** | 1% → 2% |
| Cats and dogs nearby, deletes the bad clips | 70% → 71% | 4% → 4% |

It picks a better line; it doesn't teach the model new sounds. When a baby and a
laugh score the same, fewer false clips also means fewer laughs.

### What I measured

| Test | Result |
|---|---|
| 40 recorded laughs | **27 / 40** caught |
| The same laughs, with equally loud speech on the other source | **27 / 40** caught |
| The same, if both sources are mixed first | 15 / 40 caught |
| About 8 minutes of recorded speech | **0** clips |
| False clips from other sounds | crying babies 6 / 10, coughing 3 / 20, clapping 1 / 20 |
| Time to score one source | 2–3 ms on one CPU thread |

Laughs and other sounds are from [ESC-50](https://github.com/karolpiczak/ESC-50), speech from LibriSpeech.

**Limits.** These are recordings, not real calls. I have not measured cheering,
shouting or screaming, and about one laugh in three was missed. Keep using the
hotkey for clips you can't afford to lose. To try your own recordings, see
[`voice_file.rs`](crates/recorder/examples/voice_file.rs).

## What stays on your PC

| Data | Where it goes |
|---|---|
| Voice audio | Memory only, about 5 seconds, then overwritten |
| Clips | Your clips folder, unless you press **Discord** |
| Clips posted to Discord | Straight to Discord, in your own channel |
| Problem reports | Nowhere by themselves. **Report a problem** opens [this repo's issues](https://github.com/KLHA829/Outburst/issues) in your browser |

More in [PRIVACY.md](PRIVACY.md).

## More documents

- [Architecture](ARCHITECTURE.md): how a laugh becomes a clip, and why it's built this way.
- [Privacy](PRIVACY.md): what is captured, kept and sent.
- [Third-party notices](THIRD_PARTY_NOTICES.md): FFmpeg, ONNX Runtime, YAMNet and Rust crates.

## License

[PolyForm Noncommercial 1.0.0](LICENSE), the same as Hindsight: use, study,
change and share it for any noncommercial purpose. That makes it
source-available, not open source. Hindsight is © 2026
[TheOriUHD](https://github.com/TheOriUHD); the changes are © 2026 KLHA829. Bundled components keep their
own licenses.
