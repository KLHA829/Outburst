// The card in the corner after a game. Closes by itself, unless the mouse is
// on it. The clips stay in the library either way.
const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const close = () => invoke("close_popout");

(async function boot() {
  await loadLanguage();
  const n = await invoke("review_card");
  $("#card-title").textContent = tr(n === 1 ? "{n} new clip from your game" : "{n} new clips from your game", { n });
  $("#card-time").classList.add("run");
})();

$("#card-time").addEventListener("animationend", close);
$("#card-later").onclick = close;
$("#card-go").onclick = () => invoke("open_review").catch(close);
document.addEventListener("keydown", (e) => e.key === "Escape" && close());
