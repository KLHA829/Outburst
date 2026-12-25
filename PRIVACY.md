# Privacy

What Outburst captures, keeps and sends. There is no account and no telemetry.

### 廣東話重點

- 開咗 **監聽** 先會用你隻咪。關咗就即刻停止收音，唔係淨係唔理。
- 聲音淨係喺記憶體留大約 5 秒，喺你部機度分析，**唔會上傳，唔會儲低**。
- 「從我的片段學習」淨係記低檔名、分數同你點處理條片，**唔會記低聲音**，亦唔會離開你部機。撳 **重新學習** 就會清除評分。
- 但係片段係另一回事：如果你設定咗錄桌面聲或者咪，**片段入面會有朋友把聲**。分享之前問返佢哋。
- Outburst 冇伺服器，冇帳號，冇追蹤。原版嘅分享連結、問題回報同更新檢查都已經拎走。
- 撳 **Discord**（或者 `P`）會直接將片送去你自己接駁嘅頻道。Webhook 網址加密存喺你部機，唔會寫入記錄檔。
- 開咗 **開遊戲時自動開啟** 之後，開 game 就會自動用你隻咪，閂 game 就還原。預設係關。

## What is captured

| What | When | Kept |
|---|---|---|
| Screen | While recording is on | In memory, for the clip length you set, until you save |
| Desktop or app audio, microphone | While recording is on, if chosen in Settings | With the clip |
| Microphone and voice app, for detection | Only while **Listen** is on | About 5 seconds in memory, never on disk |
| Sound scores | Only while **Listen** is on | About 30 seconds in memory |
| What you did with voice clips | Voice clips, and hotkey clips after a sound that nearly counted | File name, sound, score, time and your rating or action, for the last 200 clips. No audio |
| What happened in each clip | Every saved clip | File name, sound or game event, where in the clip, time and whether you've reviewed it, for the last 500 clips |
| Which program is in front | When a clip is saved, and every 2 seconds in the background | In memory only, to tell whether it's a game and when it closes. Names of games you add yourself are in the settings |
| Your Discord webhook | If you connect one | Encrypted for your Windows account. Never logged |

Voice detection and recording are separate, although the **Voice auto clip**
button turns on both. With **Turn on with a game**, a game turns on both, the
microphone included, until it closes. It's off by default. Turning that button or **Listen** off doesn't remove voices from clips if desktop or microphone audio is being recorded.

**Tell the people on your call.** Their voices can end up in your clips, and
the rules on recording calls depend on where you all are.

## What is sent

| Action | Sent to | Contents |
|---|---|---|
| **Discord** on a clip, or `P` | Discord, through your webhook | The selected video, and the game and what happened as text. The popup can take it back; later, delete it in Discord |
| Connecting a Discord channel | Discord | The webhook's address, to check it and read its name |
| **Report a problem** | GitHub, in your browser | Only what you type there. Nothing is filled in or attached |

That is the whole list. Hindsight's share links, problem reports and update
checks are removed. I don't run a server and receive none of this.
[GitHub issues](https://github.com/KLHA829/Outburst/issues) are public: leave
out private clips and names, and read a log before you attach it.

`scripts\setup.ps1` downloads build files from GitHub, Hugging Face and PyPI.
That happens when you build, not when you use the app. The installer downloads
Microsoft's WebView2 only if Windows doesn't have it.

## Where files are

| Files | Folder |
|---|---|
| Clips | `Videos\Outburst`, or the folder you choose |
| Settings, logs, thumbnails, previews, `voice_learning.json`, `moments.json`, `discord.bin` | `%LOCALAPPDATA%\io.github.klha829.outburst` |

Quit the app and delete those two folders to remove what it has saved. If you turned
on auto clips for CS2 or Dota 2, a small config file also stays in that game's
folder. Clips you posted stay in Discord until you delete them there.
