#!/usr/bin/env node
// Stages llama-server (llama.cpp) for one target under
// src-tauri/resources/llama/<target>/, from the release pinned in
// scripts/sidecars.lock.json. Node standard library only.
//
//   node scripts/fetch-sidecars.mjs --target win-arm64
//   node scripts/fetch-sidecars.mjs --self-test
//
// The archive is checked against the pinned sha256 before anything is
// extracted. To move to another release: change the tag and file names in the
// lock, run each target, and copy the sha256 the failure message reports once
// it matches the digest GitHub shows for the asset.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  createWriteStream,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  readlinkSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const lockPath = join(here, "sidecars.lock.json");
const usage =
  "usage: node scripts/fetch-sidecars.mjs --target <target> | --self-test";

/** Whether a file of the release archive belongs next to llama-server. */
function wanted(name) {
  if (/^llama-server(\.exe)?$/.test(name) || name.startsWith("LICENSE"))
    return true;
  if (!/\.(dll|dylib)$/.test(name)) return false;
  // Each tool keeps its code in a "<tool>-impl" library: only the server's is needed.
  if (name.includes("-impl.")) return /^(lib)?llama-server-impl\./.test(name);
  // On Windows the backends are loaded at run time from the folder, so the RPC
  // one (remote inference over sockets) can be left out. On macOS it is a
  // link-time dependency and stays.
  return name !== "ggml-rpc.dll";
}

function readLock() {
  const lock = JSON.parse(readFileSync(lockPath, "utf8"))["llama.cpp"];
  if (
    !lock ||
    !/^[\w.-]+\/[\w.-]+$/.test(lock.repo ?? "") ||
    !/^b\d+$/.test(lock.tag ?? "")
  ) {
    throw new Error(
      `${lockPath}: "llama.cpp" needs a repo ("owner/name") and a tag ("bNNNN")`,
    );
  }
  for (const [target, entry] of Object.entries(lock.targets ?? {})) {
    if (
      !/^[a-z0-9-]+$/.test(target) ||
      !/^[\w.-]+\.(zip|tar\.gz)$/.test(entry.file ?? "") ||
      !/^[0-9a-f]{64}$/.test(entry.sha256 ?? "")
    ) {
      throw new Error(
        `${lockPath}: target "${target}" needs a file (.zip or .tar.gz) and a sha256 (64 hex digits)`,
      );
    }
  }
  return lock;
}

async function download(url, to) {
  let response;
  try {
    response = await fetch(url, { redirect: "follow" });
  } catch (error) {
    throw new Error(
      `download of ${url} failed: ${error.cause?.message ?? error.message}`,
    );
  }
  if (!response.ok || !response.body)
    throw new Error(`download of ${url} refused: HTTP ${response.status}`);
  const hash = createHash("sha256");
  await pipeline(
    Readable.fromWeb(response.body),
    async function* (chunks) {
      for await (const chunk of chunks) {
        hash.update(chunk);
        yield chunk;
      }
    },
    createWriteStream(to),
  );
  return hash.digest("hex");
}

function extract(archive, into) {
  mkdirSync(into);
  // bsdtar (macOS, and tar.exe shipped with Windows 10 and later) reads both
  // .zip and .tar.gz. On Windows the system one is named in full: a GNU tar
  // from Git on the PATH cannot read a zip.
  // ponytail: GNU tar on Linux cannot read the Windows zips either; call unzip
  // there if a Linux host ever has to stage a Windows target.
  const tar =
    process.platform === "win32"
      ? join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe")
      : "tar";
  execFileSync(tar, ["-xf", archive, "-C", into], {
    stdio: ["ignore", "inherit", "inherit"],
  });
  // The macOS archive holds one top folder, the Windows ones are flat.
  const top = readdirSync(into, { withFileTypes: true });
  return top.length === 1 && top[0].isDirectory()
    ? join(into, top[0].name)
    : into;
}

/** Copies the wanted files as plain files and returns their names. */
function stage(from, to) {
  const entries = readdirSync(from, { withFileTypes: true });
  const linked = new Set(
    entries
      .filter((e) => e.isSymbolicLink())
      .map((e) => readlinkSync(join(from, e.name))),
  );
  const staged = [];
  for (const entry of entries) {
    if (!wanted(entry.name)) continue;
    const source = join(from, entry.name);
    // macOS ships libx.dylib -> libx.1.dylib -> libx.1.1.0.dylib and the
    // binaries ask for the middle name. Keep that one alone, as a real file:
    // a link to a regular file is copied under its own name, the file it
    // points to and the links to links are skipped.
    if (entry.isSymbolicLink()) {
      if (!lstatSync(join(from, readlinkSync(source))).isFile()) continue;
    } else if (!entry.isFile() || linked.has(entry.name)) {
      continue;
    }
    copyFileSync(source, join(to, entry.name));
    staged.push(entry.name);
  }
  return staged.sort();
}

async function fetchTarget(target) {
  const lock = readLock();
  const entry = lock.targets[target];
  if (!entry) {
    throw new Error(
      `unknown target "${target}" (known: ${Object.keys(lock.targets).join(", ")})\n${usage}`,
    );
  }
  const dest = join(here, "..", "src-tauri", "resources", "llama", target);
  const server = join(
    dest,
    target.startsWith("win-") ? "llama-server.exe" : "llama-server",
  );
  const stampPath = join(dest, ".sidecar");
  const stamp = `${lock.tag} ${entry.sha256}\n`;
  if (
    existsSync(server) &&
    existsSync(stampPath) &&
    readFileSync(stampPath, "utf8") === stamp
  ) {
    console.log(`${target}: llama.cpp ${lock.tag} already staged in ${dest}`);
    return;
  }

  const work = mkdtempSync(join(tmpdir(), "klythi-sidecar-"));
  try {
    const url = `https://github.com/${lock.repo}/releases/download/${lock.tag}/${entry.file}`;
    const archive = join(work, entry.file);
    console.log(`${target}: downloading ${url}`);
    const seen = await download(url, archive);
    if (seen !== entry.sha256) {
      throw new Error(
        `sha256 mismatch for ${entry.file}: got ${seen}, the lock expects ${entry.sha256}. Nothing was staged.`,
      );
    }
    const from = extract(archive, join(work, "x"));
    rmSync(dest, { recursive: true, force: true });
    mkdirSync(dest, { recursive: true });
    const staged = stage(from, dest);
    if (!existsSync(server))
      throw new Error(`${entry.file} holds no ${server.split(/[\\/]/).pop()}`);
    writeFileSync(stampPath, stamp);
    const bytes = staged.reduce(
      (sum, name) => sum + statSync(join(dest, name)).size,
      0,
    );
    console.log(
      `${target}: ${staged.length} files, ${(bytes / 1e6).toFixed(1)} MB in ${dest}`,
    );
    for (const name of staged) console.log(`  ${name}`);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

function selfTest() {
  const keep = [
    "llama-server.exe",
    "llama-server",
    "llama-server-impl.dll",
    "libllama-server-impl.dylib",
    "llama.dll",
    "llama-common.dll",
    "mtmd.dll",
    "ggml.dll",
    "ggml-base.dll",
    "ggml-cpu.dll",
    "ggml-cpu-haswell.dll",
    "libomp.dll",
    "libggml-metal.1.dylib",
    "libggml-rpc.1.dylib",
    "LICENSE",
    "LICENSE-LLVM-OpenMP",
  ];
  const drop = [
    "llama-cli.exe",
    "llama-cli-impl.dll",
    "libllama-cli-impl.dylib",
    "llama-server-impl.exe.txt",
    "ggml-rpc.dll",
    "ggml-rpc-server.exe",
    "llama.exe",
    "llama",
    "llama-connect",
    "llama-bench-impl.dll",
  ];
  for (const name of keep) assert.ok(wanted(name), `${name} should be staged`);
  for (const name of drop)
    assert.ok(!wanted(name), `${name} should be left out`);
  const lock = readLock();
  assert.ok(Object.keys(lock.targets).length > 0, "the lock lists no target");
  for (const entry of Object.values(lock.targets)) {
    assert.ok(
      entry.file.includes(`-${lock.tag}-`),
      `${entry.file} is not a ${lock.tag} asset`,
    );
  }
  console.log("fetch-sidecars: self-test passed");
}

async function main() {
  const args = process.argv.slice(2);
  if (args.length === 1 && args[0] === "--self-test") return selfTest();
  if (args.length !== 2 || args[0] !== "--target") throw new Error(usage);
  await fetchTarget(args[1]);
}

main().catch((error) => {
  console.error(`fetch-sidecars: ${error.message}`);
  process.exitCode = 1;
});
