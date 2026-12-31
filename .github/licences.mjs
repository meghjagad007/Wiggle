// The licences of Wiggle and of every library that ends up in the program, as one text.
import { execSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const run = (c) => execSync(c, { encoding: "utf8", maxBuffer: 1 << 28 });
const names = new Set(run("cargo tree --locked -p wiggle -e normal --prefix none --format {p}").split(/\r?\n/).map((l) => l.split(" ").slice(0, 2).join(" ")));
const all = JSON.parse(run("cargo metadata --locked --format-version 1")).packages.filter((p) => names.has(`${p.name} v${p.version}`));
const texts = new Map();
for (const p of all) {
  let dir = dirname(p.manifest_path);
  let files = readdirSync(dir).filter((f) => /^(licen[sc]e|copying|notice|unlicense)/i.test(f));
  // Our own crates without a copy have that of the project.
  if (!files.length && !p.source && existsSync("LICENSE-MIT")) [dir, files] = [".", ["LICENSE-MIT", "LICENSE-APACHE"]];
  if (!files.length) throw new Error(`${p.name} has no licence file`);
  for (const f of files) {
    const t = readFileSync(join(dir, f), "utf8").replace(/\r/g, "").trim();
    texts.set(t, [...(texts.get(t) ?? []), `${p.name} ${p.version} (${p.license})`]);
  }
}
console.log([...texts].map(([t, who]) => `${"=".repeat(80)}\n${[...new Set(who)].join("\n")}\n${"=".repeat(80)}\n\n${t}\n`).join("\n"));
