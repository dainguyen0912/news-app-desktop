import { readdir, readFile, writeFile } from "node:fs/promises";
import { basename, join, relative, sep } from "node:path";

const [root, version, baseUrl] = process.argv.slice(2);
if (!root || !version || !baseUrl) throw new Error("usage: node generate-update-manifest.mjs <artifacts> <version> <base-url>");

async function walk(dir) {
  const entries = await readdir(dir, { withFileTypes: true });
  const nested = await Promise.all(entries.map((entry) => entry.isDirectory() ? walk(join(dir, entry.name)) : [join(dir, entry.name)]));
  return nested.flat();
}

const files = await walk(root);
const preferences = {
  "darwin-aarch64": ".app.tar.gz.sig",
  "darwin-x86_64": ".app.tar.gz.sig",
  "windows-x86_64": ".nsis.zip.sig",
  "linux-x86_64": ".AppImage.tar.gz.sig",
};
const platforms = {};

for (const [platform, suffix] of Object.entries(preferences)) {
  const signaturePath = files.find((file) => file.includes(`${sep}${platform}${sep}`) && file.endsWith(suffix));
  if (!signaturePath) throw new Error(`missing updater signature for ${platform}`);
  const artifactPath = signaturePath.slice(0, -4);
  const relativePath = relative(root, artifactPath).split(sep).map(encodeURIComponent).join("/");
  platforms[platform] = {
    signature: (await readFile(signaturePath, "utf8")).trim(),
    url: `${baseUrl.replace(/\/$/, "")}/releases/v${version}/${relativePath}`,
  };
}

await writeFile(join(root, "latest.json"), JSON.stringify({
  version,
  notes: `Briefly ${version}`,
  pub_date: new Date().toISOString(),
  platforms,
}, null, 2));

console.log(`Generated update manifest for ${Object.keys(platforms).length} platforms`);

