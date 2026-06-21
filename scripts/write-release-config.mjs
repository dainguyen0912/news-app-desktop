import { writeFile } from "node:fs/promises";

const pubkey = process.env.TAURI_UPDATER_PUBKEY;
const baseUrl = process.env.UPDATE_BASE_URL?.replace(/\/$/, "");
if (!pubkey || !baseUrl) throw new Error("TAURI_UPDATER_PUBKEY and UPDATE_BASE_URL are required");

await writeFile(
  new URL("../src-tauri/tauri.release.conf.json", import.meta.url),
  JSON.stringify({
    bundle: { createUpdaterArtifacts: true },
    plugins: { updater: { pubkey, endpoints: [`${baseUrl}/latest.json`] } },
  }, null, 2),
);

