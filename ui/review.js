/* Going through the clips after a game: one key each, starting just before
 * the moment. Loaded after voice.js and shares its helpers.
 *
 * A decision is carried out with the next one, or on the way out, so the last
 * one can always be taken back and nothing needs an "are you sure". */

const LEAD = 5; // Seconds before the moment, enough to get the joke.
const HIGHLIGHTS = 3; // As in moments.rs.
const rv = $("#r-video");
let review = null; // { clips, done: [{ clip, keep }], pending }

const leadIn = (c) => Math.max(0, (c.moment?.at ?? 0) - LEAD);
// Whoever pressed the key did it right after, so the good part is near the end.
const reviewFrom = (c) => (c.moment?.at == null ? Math.max(0, c.duration - 15) : leadIn(c));
const TOGETHER = { laughter: "Everyone laughing", cheering: "Everyone cheering", shout: "Everyone shouting", screaming: "Everyone screaming", gasp: "Everyone gasping" };
function whatHappened(c) {
  const { what, together } = c.moment ?? {};
  return what ? tr((together && TOGETHER[what]) || SOUND_NAMES[what] || what) : "";
}
const toReview = () => clips.filter((c) => c.review != null).sort((a, b) => a.review - b.review);

/* ---------- the way in ---------- */
function drawTonight() {
  const list = gameFilter ? [] : toReview();
  $("#tonight").hidden = !list.length || !!picking;
  if (!list.length) return;
  const d = new Date(Math.max(...list.map((c) => c.created)) * 1000);
  const evening = d.getHours() >= 18 || d.getHours() < 5;
  const fresh = Date.now() - d < 12 * 36e5;
  $("#tonight-title").textContent = evening && fresh ? tr("Tonight's review") : tr("Last session's review");
  $("#tonight-sub").textContent = tr(list.length === 1 ? "{n} new clip. Keep it or let it go." : "{n} new clips. Keep the good ones, let the rest go.", { n: list.length });
  $("#tonight-thumbs").replaceChildren(...list.slice(0, 3).map((c) => {
    const img = el("img");
    img.alt = "";
    if (c.thumb) img.src = convertFileSrc(c.thumb);
    return img;
  }));
}
$("#tonight-go").onclick = () => startReview();
$("#tonight-no").onclick = async () => {
  const paths = toReview().map((c) => c.path);
  await invoke("reviewed", { paths, kept: false }).catch((e) => toast(trMessage(e), { error: true }));
  loadClips();
};

// From the card or the tray: the window may have just opened.
async function openReview() {
  if (review) return;
  await loadClips();
  if (toReview().length) startReview();
  else show("clips");
}

/* ---------- going through them ---------- */
function startReview() {
  const list = toReview();
  if (!list.length || review) return;
  show("clips");
  review = { clips: list, done: [], pending: null };
  $("#review").hidden = false;
  $("#r-end").hidden = true;
  $("#r-stage").hidden = false;
  document.activeElement?.blur();
  invoke("fullscreen", { on: true }).catch(() => {});
  showClip();
}

const at = () => review.clips[review.done.length];

function showClip() {
  const c = at();
  $("#r-bars").replaceChildren(...review.clips.map((_, i) => {
    const d = review.done[i];
    return el("i", d ? (d.keep ? "kept" : "gone") : i === review.done.length ? "now" : null);
  }));
  $("#r-undo").hidden = !review.pending;
  if (!c) return endReview();
  const n = review.done.length;
  $("#r-top").hidden = !(review.clips.length > HIGHLIGHTS && n < HIGHLIGHTS);
  $("#r-what").textContent = whatHappened(c) || tr("Saved by you");
  $("#r-meta").textContent = `${gameName(c.game)} · ${fmtClock(c.created)} · ${n + 1} / ${review.clips.length}`;
  const mark = $("#r-mark");
  mark.hidden = c.moment?.at == null || !c.duration;
  if (!mark.hidden) mark.style.left = `${(c.moment.at / c.duration) * 100}%`;
  $("#r-error").hidden = true;
  rv.src = convertFileSrc(c.path);
  rv.currentTime = reviewFrom(c);
  rv.play().catch(() => {});
}

// Carries out the last decision. The file is free by now: another one is open.
async function settle() {
  const p = review?.pending;
  if (!p) return;
  review.pending = null;
  try {
    if (p.keep) await invoke("reviewed", { paths: [p.clip.path], kept: true });
    else await invoke("delete_clip", { path: p.clip.path });
  } catch (e) {
    toast(tr(p.keep ? "Couldn't save that: {e}" : "Couldn't delete: {e}", { e: trMessage(e) }), { error: true });
  }
}

function decide(keep) {
  if (!review || !at()) return;
  settle();
  const d = { clip: at(), keep };
  review.done.push(d);
  review.pending = d;
  showClip();
}

function undo() {
  if (!review?.pending) return;
  // Only if it isn't on its way yet. What's posted has its own undo.
  dontSend(review.done.pop().clip);
  review.pending = null;
  $("#r-end").hidden = true;
  $("#r-stage").hidden = false;
  showClip();
}

function discordFromReview() {
  const c = at();
  if (c) sendToDiscord(c, 0, c.duration, () => review && at() === c && decide(true));
}

function messageFromReview() {
  const c = at();
  if (c) copyForMessage(c, 0, c.duration, () => review && at() === c && decide(true));
}

function closeVideo() {
  rv.pause();
  rv.removeAttribute("src");
  rv.load();
}

function endReview() {
  closeVideo();
  $("#r-stage").hidden = true;
  $("#r-end").hidden = false;
  const kept = review.done.filter((d) => d.keep);
  const gone = review.done.filter((d) => !d.keep);
  $("#r-end-title").textContent = kept.length ? tr("That's all of them") : tr("A clean slate");
  $("#r-end-sub").textContent = gone.length
    ? tr("{kept} kept, {gone} moved to the Recycle Bin ({size}).", { kept: kept.length, gone: gone.length, size: fmtSize(gone.reduce((a, d) => a + d.clip.size, 0)) })
    : tr("All {n} kept.", { n: kept.length });
}

async function leaveReview() {
  if (!review) return;
  closeVideo();
  $("#review").hidden = true;
  invoke("fullscreen", { on: false }).catch(() => {});
  await settle();
  review = null;
  loadClips();
}

/* ---------- controls ---------- */
$("#r-keep").onclick = () => decide(true);
$("#r-delete").onclick = () => decide(false);
$("#r-discord").onclick = discordFromReview;
$("#r-dm").onclick = messageFromReview;
$("#r-undo").onclick = $("#r-end-undo").onclick = undo;
$("#r-close").onclick = $("#r-done").onclick = leaveReview;
const playPause = () => (rv.paused ? rv.play().catch(() => {}) : rv.pause());
rv.onclick = playPause;
rv.onerror = () => review && rv.getAttribute("src") && ($("#r-error").hidden = false);
rv.onended = () => {
  rv.currentTime = at() ? reviewFrom(at()) : 0;
  rv.play().catch(() => {});
};
rv.ontimeupdate = () => ($("#r-fill").style.width = `${rv.duration ? (rv.currentTime / rv.duration) * 100 : 0}%`);
$("#r-track").addEventListener("pointerdown", (e) => {
  const r = $("#r-track").getBoundingClientRect();
  if (rv.duration) rv.currentTime = ((e.clientX - r.left) / r.width) * rv.duration;
});

// Before any other shortcut, and nothing else hears them meanwhile.
window.addEventListener("keydown", (e) => {
  if (!review || document.querySelector("dialog[open]")) return;
  e.stopPropagation();
  if (e.ctrlKey || e.altKey || e.metaKey || e.key === "Tab") return;
  const playing = !!at();
  const actions = {
    k: () => decide(true),
    d: () => decide(false),
    Delete: () => decide(false),
    p: discordFromReview,
    c: messageFromReview,
    z: undo,
    " ": playPause,
    ArrowLeft: () => (rv.currentTime = Math.max(0, rv.currentTime - 2)),
    ArrowRight: () => (rv.currentTime = Math.min(rv.duration || 0, rv.currentTime + 2)),
  };
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (key === "Escape" || (key === "Enter" && !playing)) {
    e.preventDefault();
    return leaveReview();
  }
  // A held key shouldn't run through all of them.
  const run = actions[key];
  if (!run || (e.repeat && !key.startsWith("Arrow"))) return;
  e.preventDefault();
  if (playing || key === "z") run();
}, true);

function repaintReview() {
  if (review && at()) showClip();
  drawTonight();
}
drawTonight();
