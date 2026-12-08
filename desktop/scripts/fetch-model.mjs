// Downloads the speech model and its Neural Engine encoder that ship inside
// the app, once, and checks them. They're too large for git, so builds fetch
// them into src-tauri/resources/models.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync, mkdirSync, renameSync, rmSync, statSync } from "node:fs";
import { join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";

const BASE = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
const DIR = join(import.meta.dirname, "..", "src-tauri", "resources", "models");

const MODEL = {
  file: "ggml-large-v3-turbo-q5_0.bin",
  size: 574041195,
  sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
};
const ENCODER = {
  file: "ggml-large-v3-turbo-encoder.mlmodelc.zip",
  size: 1173393014,
  sha256: "84bedfe895bd7b5de6e8e89a0803dfc5addf8c0c5bc4c937451716bf7cf7988a",
  // What the zip unpacks to; whisper.cpp looks for it next to the model.
  folder: "ggml-large-v3-turbo-encoder.mlmodelc",
};

async function download({ file, size, sha256 }) {
  const dest = join(DIR, file);
  const part = `${dest}.part`;
  console.log(`Downloading ${file} (${Math.round(size / 1024 ** 2)} MB)…`);
  const response = await fetch(`${BASE}/${file}`);
  if (!response.ok || !response.body) throw new Error(`${file}: ${response.status} ${response.statusText}`);
  await pipeline(Readable.fromWeb(response.body), createWriteStream(part));

  const hash = createHash("sha256");
  await pipeline(createReadStream(part), hash);
  const actual = hash.digest("hex");
  if (actual !== sha256) {
    rmSync(part, { force: true });
    throw new Error(`${file}: checksum mismatch (got ${actual})`);
  }
  renameSync(part, dest);
  return dest;
}

mkdirSync(DIR, { recursive: true });

const model = join(DIR, MODEL.file);
if (!existsSync(model) || statSync(model).size !== MODEL.size) {
  await download(MODEL);
}

const encoder = join(DIR, ENCODER.folder);
if (!existsSync(join(encoder, "coremldata.bin"))) {
  const zip = await download(ENCODER);
  rmSync(encoder, { recursive: true, force: true });
  execFileSync("/usr/bin/ditto", ["-x", "-k", zip, DIR]);
  rmSync(zip);
  if (!existsSync(join(encoder, "coremldata.bin"))) throw new Error(`${ENCODER.file} didn't contain ${ENCODER.folder}`);
}
