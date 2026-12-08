// Downloads the speech model that ships inside the app, once, and checks it.
// The file is too large for git, so builds fetch it into src-tauri/resources.

import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync, mkdirSync, renameSync, rmSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";

const FILE = "ggml-large-v3-turbo-q5_0.bin";
const URL = `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/${FILE}`;
const SIZE = 574041195;
const SHA256 = "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2";

const dest = join(import.meta.dirname, "..", "src-tauri", "resources", FILE);

async function sha256(path) {
  const hash = createHash("sha256");
  await pipeline(createReadStream(path), hash);
  return hash.digest("hex");
}

if (existsSync(dest) && statSync(dest).size === SIZE) {
  process.exit(0);
}

mkdirSync(dirname(dest), { recursive: true });
const part = `${dest}.part`;
console.log(`Downloading ${FILE} (${Math.round(SIZE / 1024 ** 2)} MB)…`);
const response = await fetch(URL);
if (!response.ok || !response.body) {
  console.error(`Download failed: ${response.status} ${response.statusText}`);
  process.exit(1);
}
await pipeline(Readable.fromWeb(response.body), createWriteStream(part));

const actual = await sha256(part);
if (actual !== SHA256) {
  rmSync(part, { force: true });
  console.error(`Checksum mismatch for ${FILE}: got ${actual}`);
  process.exit(1);
}
renameSync(part, dest);
console.log(`Saved ${dest}`);
