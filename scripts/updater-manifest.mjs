// Writes target/release/bundle/latest.json, the file the desktop app's updater
// reads from the newest GitHub release (plugins.updater in tauri.conf.json).
// Run after `npx tauri build` with TAURI_SIGNING_PRIVATE_KEY set, on a v* tag.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const version = conf.version;
const tag = process.env.GITHUB_REF_NAME ?? `v${version}`;
if (tag !== `v${version}`) {
  console.error(`tag ${tag} does not match the app version ${version} in src-tauri/tauri.conf.json`);
  process.exit(1);
}
const dir = "target/release/bundle/nsis";
const exe = readdirSync(dir).find((f) => f.includes(`_${version}_`) && f.endsWith("-setup.exe"));
if (!exe) throw new Error(`no NSIS installer in ${dir}`);
const signature = readFileSync(join(dir, `${exe}.sig`), "utf8").trim();
// GitHub turns spaces in asset names into dots ("WT Companion_..." -> "WT.Companion_...").
const asset = exe.replace(/ /g, ".");
const repo = process.env.GITHUB_REPOSITORY ?? "ccxmxrgo/wt-companion";
const manifest = {
  version,
  notes: `WT Companion ${version}`,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": { signature, url: `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(asset)}` },
  },
};
writeFileSync("target/release/bundle/latest.json", JSON.stringify(manifest, null, 2));
console.log(`latest.json for ${version} -> ${asset}`);
