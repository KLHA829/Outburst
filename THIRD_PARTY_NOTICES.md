# Third-party notices

What Outburst, an unofficial fork of [Hindsight](https://github.com/TheOriUHD/hindsight), bundles or is built on.
Each component keeps its own license; the app itself is covered by [LICENSE](LICENSE).

## FFmpeg

Outburst ships unmodified FFmpeg 8.1 shared libraries (`avcodec`, `avformat`,
`avutil`, `avfilter`, `avdevice`, `swscale`, `swresample`) and `ffmpeg.exe`,
built with the LGPL configuration (no GPL or non-free components).

- License: GNU Lesser General Public License v3 (see `FFMPEG-LICENSE.txt`), which
  builds on the GNU General Public License v3 (see `GPL-3.0.txt`)
- Version: n8.1.4-45-gf8dfad3613. `ffmpeg.exe -version` prints it with the build options
- Source: https://github.com/FFmpeg/FFmpeg/tree/f8dfad3613
- Build scripts, and the libraries built into it: https://github.com/BtbN/FFmpeg-Builds

The libraries are dynamically linked and can be replaced with compatible builds.

## ONNX Runtime

Outburst ships Microsoft's unmodified `onnxruntime.dll` 1.30.1 to run the sound
model for voice clips.

- License: MIT (see `ONNXRUNTIME-LICENSE.txt` and `ONNXRUNTIME-NOTICES.txt`)
- Source: https://github.com/microsoft/onnxruntime

## Sound model

`voice.onnx` is `mn20_as` from EfficientAT by Florian Schmid, Khaled Koutini and
Gerhard Widmer, trained further here to tell laughs, cheers, shouts and screams
from coughs, sighs, crying and speech. No recordings are included.

- License: MIT (see `EFFICIENTAT-LICENSE.txt`)
- Original: https://github.com/fschmid56/EfficientAT
- Trained further on [VocalSound](https://github.com/YuanGongND/vocalsound)
  (CC BY-SA 4.0), [FSD50K](https://zenodo.org/records/4060432) (Creative Commons,
  per recording) and [LibriSpeech](https://www.openslr.org/12) (CC BY 4.0)

## Rust crates

Outburst is built on Tauri, windows-rs, ffmpeg-sys-next, serde, ort and other
crates. `THIRD_PARTY_LICENSES.txt`, next to the installed app, lists each one
with its version, source and license text. `scripts/licenses.js` makes it.

These are under the Mozilla Public License 2.0 and used unmodified. Their source
is on crates.io: [cssparser](https://crates.io/crates/cssparser),
[cssparser-macros](https://crates.io/crates/cssparser-macros),
[dtoa-short](https://crates.io/crates/dtoa-short),
[option-ext](https://crates.io/crates/option-ext),
[selectors](https://crates.io/crates/selectors).
