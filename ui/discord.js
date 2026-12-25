/* One key to the user's own Discord channel. Loaded after review.js.
 *
 * Sending takes a while and only one job runs at a time, so clips wait their
 * turn here and going through a review never has to stop for it. */

let channel = null; // Name of the connected webhook.
let afterConnect = null;
const toSend = []; // { c, start, end }

function drawDiscord() {
  $("#discord-desc").textContent = channel != null ? tr("Connected to {name}. Press P on a clip to post it.", { name: channel }) : tr("Post clips to a channel with one key.");
  $("#discord-set").textContent = channel != null ? tr("Disconnect") : tr("Connect");
}

/* `started` runs once it's really going to be sent, not if the user backs out. */
function sendToDiscord(c, start, end, started = null) {
  const go = () => {
    toSend.push({ c, start, end });
    if (busy) toast(tr("Queued for Discord"));
    started?.();
    sendNext();
  };
  if (channel != null) return go();
  openDiscord(go);
}

function dontSend(c) {
  const i = toSend.findIndex((s) => s.c === c);
  if (i >= 0) toSend.splice(i, 1);
}

// Also called whenever a job ends.
function sendNext() {
  if (busy || !toSend.length) return;
  const { c, start, end } = toSend.shift();
  const text = [c.game && gameName(c.game), whatHappened(c)].filter(Boolean).join(" · ");
  runJob("Discord", "discord_send", { path: c.path, start, end, text }, {
    verb: tr("Preparing for {name}", { name: "Discord" }),
    done: (message) => toast(tr("Sent to {name}", { name: channel ?? "Discord" }), { action: { label: tr("Take back"), run: () => takeBack(message) } }),
  });
}

async function takeBack(message) {
  $("#toast").hidden = true;
  try {
    await invoke("discord_take_back", { message });
    toast(tr("Taken back from Discord"));
  } catch (e) {
    toast(tr("Couldn't take it back: {e}", { e: trMessage(e) }), { error: true });
  }
}

/* ---------- direct messages ---------- */
/* Webhooks only reach channels, and Discord bans apps that send messages as the
 * user. So this gets everything ready and the user pastes it. */
function copyForMessage(c, start, end, started = null) {
  if (busy) return toast(tr("Wait for the current job to finish"));
  const { mb, file } = PRESETS.discord;
  runJob(tr("Copy"), "export_clip", { path: c.path, start, end, targetMb: mb, codec: "h264", label: file }, {
    verb: tr("Preparing for {name}", { name: file }),
    done: async (path) => {
      await invoke("copy_file", { path });
      toast(tr("Copied. Pick a chat in Discord and press Ctrl+V."), { action: { label: tr("Open Discord"), run: () => invoke("open_discord") } });
    },
  });
  started?.();
}
$("#p-dm").onclick = () => cur && copyForMessage(cur, trim.start, trim.end);

/* ---------- connecting ---------- */
function openDiscord(then = null) {
  afterConnect = then;
  $("#discord-address").value = "";
  $("#discord-result").textContent = "";
  $("#discord").showModal();
  $("#discord-address").focus();
}
$("#discord-cancel").onclick = () => $("#discord").close();
$("#discord").addEventListener("close", () => {
  $("#discord-address").value = "";
  afterConnect = null;
});
$("#discord-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("#discord-connect").disabled = true;
  $("#discord-result").textContent = "";
  try {
    channel = await invoke("discord_connect", { address: $("#discord-address").value });
    drawDiscord();
    // Closed meanwhile: connected, but whatever was going to be sent isn't.
    const then = $("#discord").open ? afterConnect : null;
    $("#discord").close();
    if (then) then();
    else toast(tr("Connected to {name}", { name: channel }));
  } catch (err) {
    $("#discord-result").textContent = trMessage(err);
  }
  $("#discord-connect").disabled = false;
});
$("#discord-set").onclick = async () => {
  if (channel == null) return openDiscord();
  try {
    await invoke("discord_forget");
    channel = null;
    toSend.length = 0;
    toast(tr("Disconnected"));
  } catch (e) {
    toast(trMessage(e), { error: true });
  }
  drawDiscord();
};
$("#p-discord").onclick = () => cur && sendToDiscord(cur, trim.start, trim.end);

invoke("discord_connected").catch(() => null).then((name) => {
  channel = name;
  drawDiscord();
});
