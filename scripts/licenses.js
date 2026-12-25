// Collects the license texts of every Rust crate in the app into
// THIRD_PARTY_LICENSES.txt, which ships with the installer. Run it after
// changing dependencies: node scripts/licenses.js
const { execFileSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..");
const run = (args) => execFileSync("cargo", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
const target = "x86_64-pc-windows-msvc";
const meta = JSON.parse(run(["metadata", "--format-version", "1", "--locked", "--filter-platform", target]));

// Follow what ends up in the exe: no build scripts, no tests.
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const seen = new Set();
const queue = meta.packages.filter((p) => p.name === "outburst").map((p) => p.id);
while (queue.length) {
  const id = queue.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) queue.push(d.pkg);
}
const crates = meta.packages.filter((p) => seen.has(p.id) && p.source).sort((a, b) => a.name.localeCompare(b.name));

const texts = new Map(); // text -> crates
const missing = [];
for (const c of crates) {
  const dir = path.dirname(c.manifest_path);
  const files = fs.readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(f) && fs.statSync(path.join(dir, f)).isFile());
  if (!files.length) missing.push(c);
  for (const f of files) {
    const text = fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n").trim();
    if (!texts.has(text)) texts.set(text, new Set());
    texts.get(text).add(`${c.name} ${c.version}`);
  }
}

const line = "=".repeat(78);
let out = `Licenses of the Rust crates in Outburst\n\n${crates.map((c) => `${c.name} ${c.version}: ${c.license ?? "see below"}  ${c.repository ?? ""}`.trimEnd()).join("\n")}\n`;
if (missing.length) out += `\nThese packages carry no license file. Their license is the one named above:\n${missing.map((c) => `${c.name} ${c.version} (${c.authors.join(", ") || "see repository"})`).join("\n")}\n`;
for (const [text, who] of texts) out += `\n${line}\n${[...who].join(", ")}\n${line}\n\n${text}\n`;
fs.writeFileSync(path.join(root, "THIRD_PARTY_LICENSES.txt"), out);
const odd = crates.filter((c) => !/MIT|Apache|BSD|ISC|Zlib|Unicode|CC0|Unlicense|WTFPL|0BSD|BSL/.test(c.license ?? ""));
console.log(`${crates.length} crates, ${texts.size} texts, ${missing.length} without a file. Check by hand: ${odd.map((c) => `${c.name} (${c.license})`).join(", ") || "none"}`);
