/* The Voice page. Loaded after app.js and shares its helpers and settings. */

const voiceForm = $("#voice-form");
const VOICE_RANGES = {
  voice_pre_secs: (n) => tr("{n} s", { n }),
  voice_delay_secs: (n) => tr("{n} s", { n }),
  voice_cooldown_secs: (n) => (n ? tr("{n} s", { n }) : tr("Off")),
};
const PEAKS_PER_SEC = 50; // One per 20 ms, see PEAK_FRAMES in capture.rs.
const HISTORY = 2048;
const FLOOR_DB = -60;
// Heard means this many of the last second's peaks were clearly above a quiet
// room. Speech is sustained; a key press or a click is only a few.
const HEARD_DB = -45;
const HEARD_PEAKS = 15;
const ENOUGH = 3; // As in tune.rs.

// Sensitivity 0 to 100 is a score of 0.8 down to 0.05; the default, 0.2, is 50.
const toScore = (sensitivity) => 0.8 * 0.0625 ** (sensitivity / 100);
const toSensitivity = (score) => Math.round((Math.log(score / 0.8) / Math.log(0.0625)) * 100);
const SOUND_ORDER = ["laughter", "cheering", "shout", "screaming", "gasp"]; // As in trigger.rs.
const SOUND_NAMES = { laughter: "Laugh", cheering: "Cheer", shout: "Shout", screaming: "Scream", gasp: "Gasp" };
const soundRows = SOUND_ORDER.map((id) => $(`[data-sound=${id}]`));
let recentShown = "";

const toDb = (x) => (x > 0 ? Math.max(20 * Math.log10(x), -99) : -99);
const toHeight = (x) => Math.min(1, Math.max(0, 1 - toDb(x) / FLOOR_DB));

const sources = ["mic", "app"].map((key) => ({
  key,
  card: $(`#voice-${key}`),
  peaks: new Float32Array(HISTORY),
  state: null,
  shown: 0,
  hold: 0,
  best: 0,
  heard: false,
}));
let voiceStatus = null;
let voicePos = 0; // Newest peak received.
let drawPos = 0; // Where the scope is; glides towards voicePos.
let voiceApps = [];

/* ---------- controls ---------- */
function fillVoice() {
  if (!settings) return;
  $("#voice-on").checked = settings.voice_enabled;
  $("#nav-voice").classList.toggle("listening", settings.voice_enabled);
  fillDeviceSelect($("#voice-device"), inputDevices, settings.input_device, tr("Windows default"));

  const sel = $("#voice-app-select");
  const current = settings.voice_app;
  const apps = [{ exe: "Discord.exe", name: "Discord" }, ...(current ? [current] : []), ...voiceApps];
  sel.replaceChildren(el("option", null, tr("No app, microphone only")));
  sel.firstChild.value = "";
  const seen = new Set();
  for (const a of apps) {
    const id = a.exe.toLowerCase();
    if (seen.has(id)) continue;
    seen.add(id);
    const o = el("option", null, a.name);
    o.value = JSON.stringify({ exe: a.exe, name: a.name });
    o.selected = current?.exe.toLowerCase() === id;
    sel.append(o);
  }

  for (const r of soundRows) r.querySelector("input").checked = settings.voice_sounds.includes(r.dataset.sound);
  voiceForm.elements.voice_learn.checked = settings.voice_learn;
  voiceForm.elements.sensitivity.value = toSensitivity(settings.voice_threshold);
  for (const name of Object.keys(VOICE_RANGES)) voiceForm.elements[name].value = settings[name];
  showVoiceValues();
  drawAutoClip();
  paintSources();
  paintDetector();
}

function showVoiceValues() {
  const f = voiceForm.elements;
  for (const r of voiceForm.querySelectorAll("input[type=range]")) {
    r.style.setProperty("--fill", `${((r.value - r.min) / (r.max - r.min)) * 100}%`);
  }
  paintLearning();
  $("#v-sensitivity").textContent = `${f.sensitivity.value}%`;
  for (const [name, fmt] of Object.entries(VOICE_RANGES)) $(`#v-${name}`).textContent = fmt(Number(f[name].value));

  const pre = Number(f.voice_pre_secs.value);
  const post = Number(f.voice_delay_secs.value);
  const kept = Math.min(pre + post, settings.buffer_secs);
  $("#span-pre").style.flexGrow = Math.max(kept - post, 0.5);
  $("#span-post").style.flexGrow = Math.max(post, 0.5);
  $("#span-pre-text").textContent = tr("{n} s before", { n: Math.max(kept - post, 0) });
  $("#span-post-text").textContent = post ? tr("{n} s or more after", { n: post }) : "";
  const short = pre + post > settings.buffer_secs;
  $("#span-note").textContent = short
    ? tr("Clips stop at {n} s, your clip length in Settings. Raise it there to keep more.", { n: settings.buffer_secs })
    : tr("{n} s clip, longer if the moment goes on", { n: kept });
  $("#span-note").classList.toggle("warn", short);
}

/* What each sound has to score. While the slider moves, everything follows it. */
function thresholds() {
  const slider = Number(voiceForm.elements.sensitivity.value);
  const learned = voiceStatus?.learning?.thresholds;
  const settled = settings.voice_learn && learned && slider === toSensitivity(settings.voice_threshold);
  return SOUND_ORDER.map((_, i) => (settled ? learned[i] : toScore(slider)));
}

function paintLearning() {
  if (!settings) return;
  const base = Number(voiceForm.elements.sensitivity.value);
  const now = thresholds();
  now.forEach((t, i) => soundRows[i].style.setProperty("--line-at", t));
  const clips = voiceStatus?.learning?.clips || [];
  const total = clips.reduce((a, b) => a + b, 0);
  const moved = SOUND_ORDER.map((id, i) => ({ id, to: toSensitivity(now[i]) })).filter((m) => m.to !== base);
  const list = moved.map((m) => `${tr(SOUND_NAMES[m.id])} ${m.to}%`).join(language === "zh-TW" ? "、" : ", ");
  const note = !settings.voice_learn ? tr("Off. Every sound uses the sensitivity above.")
    : moved.length ? tr("Sensitivity adjusted for you: {list}", { list })
    : Math.max(0, ...clips) >= ENOUGH ? tr("Learned from {n} clips. The sensitivity above already suits you.", { n: total })
    : tr("Rate, send or delete voice clips, and each sound adjusts after {n} of them.", { n: ENOUGH });
  if ($("#learn-note").textContent !== note) $("#learn-note").textContent = note;
  $("#learn-reset").hidden = !total;
}

function rateButton(clip, good, now) {
  const b = el("button", good ? "icon-btn" : "icon-btn bad");
  b.type = "button";
  b.title = good ? tr("Worth a clip") : tr("Not worth a clip");
  b.setAttribute("aria-label", b.title);
  b.setAttribute("aria-pressed", now === good);
  b.innerHTML = '<svg class="ic"><use href="#i-good"/></svg>';
  b.onclick = () => invoke("rate_clip", { path: clip, good }).catch((e) => toast(trMessage(e), { error: true }));
  return b;
}

voiceForm.addEventListener("submit", (e) => e.preventDefault());
voiceForm.addEventListener("input", (e) => e.target.type === "range" && showVoiceValues());
voiceForm.addEventListener("change", (e) => {
  const { name, value } = e.target;
  if (name === "voice_learn") return pushSettings({ ...settings, voice_learn: e.target.checked });
  if (e.target.type === "checkbox") {
    pushSettings({ ...settings, voice_sounds: SOUND_ORDER.filter((_, i) => soundRows[i].querySelector("input").checked) });
    return;
  }
  if (name === "sensitivity") pushSettings({ ...settings, voice_threshold: toScore(Number(value)) });
  else if (name in VOICE_RANGES) pushSettings({ ...settings, [name]: Number(value) });
});
$("#voice-on").addEventListener("change", (e) => {
  resetScope();
  pushSettings({ ...settings, voice_enabled: e.target.checked });
});
/* One button for all of it: a voice clip needs the listener and the recording.
 * Turning it off leaves the recording alone, since the hotkey uses that too. */
const autoClipOn = () => !!settings?.voice_enabled && !!settings.enabled;
function setAutoClip(on) {
  if (!settings) return;
  if (on !== settings.voice_enabled) resetScope();
  pushSettings({ ...settings, voice_enabled: on, enabled: settings.enabled || on });
}
function drawAutoClip() {
  $("#auto-clip").setAttribute("aria-pressed", autoClipOn());
  $("#auto-clip-state").textContent = autoClipOn() ? tr("On") : tr("Off");
}
$("#auto-clip").addEventListener("click", () => setAutoClip(!autoClipOn()));
$("#voice-start").addEventListener("click", () => setAutoClip(true));
$("#voice-device").addEventListener("change", (e) => {
  resetScope();
  pushSettings({ ...settings, input_device: e.target.value || null });
});
$("#voice-app-select").addEventListener("change", (e) => {
  resetScope();
  pushSettings({ ...settings, voice_app: e.target.value ? JSON.parse(e.target.value) : null });
});
$("#learn-reset").addEventListener("click", () => invoke("forget_ratings").catch((e) => toast(trMessage(e), { error: true })));
$("#detect-resume").addEventListener("click", () => $("#toggle-rec").click());
$("#nav-voice").addEventListener("click", async () => {
  loadAudioDevices();
  voiceApps = await invoke("audio_apps").catch(() => []);
  fillVoice();
});

/* ---------- live data ---------- */
function resetScope() {
  voicePos = drawPos = 0;
  for (const s of sources) {
    s.peaks.fill(0);
    s.state = null;
    s.shown = s.hold = s.best = 0;
    s.heard = false;
  }
}

function takeStatus(st) {
  voiceStatus = st;
  const pos = st.sources[0]?.position ?? 0;
  if (pos < voicePos) resetScope(); // The listener restarted.
  sources.forEach((s, i) => {
    s.state = st.sources[i] || null;
    if (!s.state) return;
    const { peaks, position } = s.state;
    // Silence for whatever happened while this page wasn't looking.
    const from = position - peaks.length;
    for (let p = Math.max(voicePos, from - HISTORY); p < from; p++) s.peaks[p % HISTORY] = 0;
    peaks.forEach((v, k) => {
      s.peaks[(from + k) % HISTORY] = v;
      if (from + k >= voicePos) s.best = Math.max(s.best, v);
    });
    if (peaks.filter((v) => toDb(v) > HEARD_DB).length >= HEARD_PEAKS) s.heard = true;
  });
  if (pos - voicePos > PEAKS_PER_SEC) drawPos = pos;
  voicePos = pos;
}

(async function pollVoice() {
  let failures = 0;
  for (;;) {
    const visible = view === "voice" && !document.hidden;
    if (visible) {
      try {
        takeStatus(await invoke("voice_status"));
        failures = 0;
      } catch {
        // A single miss is normal while the recorder accepts another request.
        if (++failures > 10) voiceStatus = null;
      }
      paintSources();
      paintDetector();
    }
    await new Promise((r) => setTimeout(r, visible ? 50 : 300));
  }
})();

function paintSources() {
  const on = !!settings?.voice_enabled;
  const offline = on && !voiceStatus;
  $("#voice-idle").hidden = on;
  $("#voice-state").textContent = !on ? tr("Off") : offline ? tr("Connecting to the recorder") : tr("Listening");
  $("#voice-state").classList.toggle("on", on && !offline);
  $("#voice-app-name").textContent = settings?.voice_app?.name || tr("Voice app");
  $("#key-app").textContent = settings?.voice_app?.name || tr("No app");

  for (const s of sources) {
    const missing = s.key === "app" && !settings?.voice_app;
    const live = on && !!s.state?.live;
    const heard = live && s.heard;
    s.card.classList.toggle("live", live);
    s.card.classList.toggle("heard", heard);
    s.card.querySelector(".src-state").textContent =
      missing ? tr("Not used")
      : !on ? tr("Off")
      : !s.state ? tr("Connecting")
      : !live ? (s.key === "mic" ? tr("No microphone found") : tr("Not running"))
      : heard ? tr("Working")
      : tr("Connected, quiet");
    s.card.querySelector(".src-hint").textContent =
      missing ? tr("Pick an app to hear your teammates too.")
      : !live ? (s.key === "app" && on && s.state ? tr("It's picked up as soon as it starts.") : "")
      : heard ? tr("Loudest so far: {db} dB", { db: Math.round(toDb(s.best)) })
      : s.key === "mic" ? tr("Say something to test it.") : tr("Ask someone in your call to speak.");
  }
}

/* ---------- detection ---------- */
function paintDetector() {
  const on = !!settings?.voice_enabled;
  const d = on ? voiceStatus?.detector : null;
  const live = !!d?.ready && !d.error;
  const paused = on && status && !status.recording;
  let title = tr("Off"), sub = tr("Start listening to clip laughs and shouts automatically.");
  let ring = 0, count = "";
  if (d?.error) [title, sub] = [tr("Detection isn't available"), trMessage(d.error)];
  else if (on && !live) [title, sub] = [tr("Starting"), tr("Loading the sound model.")];
  else if (live && d.phase === "waiting") {
    title = tr("{sound} detected", { sound: tr(SOUND_NAMES[d.sound]) });
    sub = paused ? tr("Recording is paused, so this one can't be saved.") : tr("Saving once the moment is over.");
    ring = settings.voice_delay_secs ? 1 - d.secs / settings.voice_delay_secs : 1;
    count = Math.ceil(d.secs);
  } else if (live && paused) [title, sub] = [tr("Recording is paused"), tr("Sounds are still detected, but there's nothing to save until you resume.")];
  else if (live && d.phase === "cooldown") {
    title = tr("Taking a break");
    sub = tr("Waiting before the next voice clip.");
    ring = settings.voice_cooldown_secs ? d.secs / settings.voice_cooldown_secs : 0;
    count = Math.ceil(d.secs);
  } else if (live) {
    title = tr("Watching");
    sub = settings.voice_sounds.length ? tr("A clip is saved when a bar crosses its line.") : tr("Pick at least one sound below.");
  }
  $("#detect-title").textContent = title;
  $("#detect-sub").textContent = sub;
  $("#detect-resume").hidden = !(paused && live);
  $("#ring-fill").style.strokeDashoffset = 1 - Math.min(1, Math.max(0, ring));
  $("#ring-text").textContent = count;
  $("#detect").classList.toggle("live", live);
  $("#detect").classList.toggle("hit", live && d.phase === "waiting");
  paintLearning();
  const needed = settings ? thresholds() : [];
  soundRows.forEach((row, i) => {
    const v = live ? d.scores[i] : 0;
    row.querySelector(".conf").style.setProperty("--score", v.toFixed(3));
    row.querySelector("output").textContent = `${Math.round(v * 100)}%`;
    row.classList.toggle("over", live && v >= needed[i] && settings.voice_sounds.includes(row.dataset.sound));
  });

  const recent = voiceStatus?.recent || [];
  const key = language + JSON.stringify(recent);
  if (key === recentShown) return;
  recentShown = key;
  $("#recent").replaceChildren(...recent.map((r) => {
    const li = el("li", r.error ? "failed" : null);
    li.append(el("b", null, tr(SOUND_NAMES[r.sound])), el("span", "sub", fmtClock(r.at)), el("span", "what", r.error ? tr("Not saved: {e}", { e: trMessage(r.error) }) : r.clip.split("\\").pop()));
    if (r.clip) {
      const rate = el("span", "rate");
      rate.append(rateButton(r.clip, true, r.good), rateButton(r.clip, false, r.good));
      const b = el("button", "btn small-btn", tr("Show"));
      b.type = "button";
      b.onclick = () => invoke("show_in_folder", { path: r.clip });
      li.append(rate, b);
    }
    return li;
  }));
}

/* ---------- drawing ---------- */
const canvas = $("#scope");
const ctx = canvas.getContext("2d");
const css = getComputedStyle(document.documentElement);
const COLORS = { mic: css.getPropertyValue("--accent").trim(), app: css.getPropertyValue("--voice-app").trim() };
const LINE = css.getPropertyValue("--line").trim();
const LABEL = css.getPropertyValue("--text-3").trim();
const PITCH = 5; // px per bar
const PER_BAR = 2; // peaks per bar
let lastFrame = 0;

function drawScope(dt) {
  const w = canvas.clientWidth, h = canvas.clientHeight, dpr = window.devicePixelRatio || 1;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  const running = settings?.voice_enabled && voiceStatus?.listening;
  if (running) {
    // Data arrives in steps; run at its speed and correct gently.
    drawPos += dt * PEAKS_PER_SEC;
    drawPos += (voicePos - drawPos) * Math.min(1, dt * 4);
    drawPos = Math.min(drawPos, voicePos);
  }

  const mid = Math.round((h - 20) / 2), reach = mid - 14;
  const xOf = (peak) => w - 14 - ((drawPos - peak) / PER_BAR) * PITCH;
  ctx.font = '11px "Segoe UI Variable Text", "Segoe UI", sans-serif';
  ctx.textAlign = "center";
  for (let s = 0; ; s += 2) {
    const x = Math.round(xOf(drawPos - s * PEAKS_PER_SEC)) + 0.5;
    if (x < 30) break;
    ctx.strokeStyle = LINE;
    ctx.beginPath();
    ctx.moveTo(x, 10);
    ctx.lineTo(x, h - 22);
    ctx.stroke();
    ctx.fillStyle = LABEL;
    ctx.fillText(s ? tr("{n} s ago", { n: s }) : tr("Now"), Math.min(x, w - 20), h - 6);
  }

  const last = Math.floor(drawPos / PER_BAR) - 1;
  const count = Math.min(Math.ceil(w / PITCH), HISTORY / PER_BAR - 60);
  for (const s of sources) {
    const up = s.key === "mic";
    ctx.fillStyle = COLORS[s.key];
    for (let b = last; b > last - count; b--) {
      let v = 0;
      if (b >= 0) for (let k = 0; k < PER_BAR; k++) v = Math.max(v, s.peaks[(b * PER_BAR + k) % HISTORY]);
      const x = xOf((b + 1) * PER_BAR);
      if (x < -PITCH) break;
      const len = Math.max(1.5, toHeight(v) * reach);
      ctx.globalAlpha = (running ? 0.4 + 0.6 * toHeight(v) : 0.25) * Math.min(1, Math.max(0, x / 90));
      ctx.beginPath();
      ctx.roundRect(x - 1.5, up ? mid - 1.5 - len : mid + 1.5, 3, len, 1.5);
      ctx.fill();
    }
  }
  ctx.globalAlpha = 1;
}

function drawMeters(dt) {
  for (const s of sources) {
    const target = settings?.voice_enabled && s.state?.live ? toHeight(s.state.level) : 0;
    s.shown += (target - s.shown) * Math.min(1, dt * (target > s.shown ? 30 : 8));
    s.hold = Math.max(s.shown, s.hold - dt * 0.25);
    const bar = s.card.querySelector(".meter");
    bar.style.setProperty("--level", s.shown.toFixed(4));
    bar.style.setProperty("--hold", s.hold.toFixed(4));
    const db = s.state?.live ? toDb(s.state.level) : -99;
    s.card.querySelector(".src-db").textContent = settings?.voice_enabled && db > -99 ? `${Math.round(db)} dB` : "–";
  }
}

requestAnimationFrame(function frame(now) {
  const dt = Math.min(0.1, (now - lastFrame) / 1000);
  lastFrame = now;
  if (view === "voice") {
    drawScope(dt);
    drawMeters(dt);
  }
  requestAnimationFrame(frame);
});

fillVoice();
