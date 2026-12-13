import { spawn } from "node:child_process";
import { mkdtempSync, mkdirSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import assert from "node:assert/strict";
mkdirSync(".build", { recursive: true });
const home = mkdtempSync(resolve(".build/codex-"));
const cli =
  process.env.DWP_CODEX_JS ||
  join(
    process.env.APPDATA || "",
    "npm/node_modules/@openai/codex/bin/codex.js",
  );
const cmd = existsSync(cli) ? process.execPath : "codex";
const args = [...(existsSync(cli) ? [cli] : []), "app-server"];
const proc = spawn(cmd, args, {
  env: { ...process.env, CODEX_HOME: home },
  cwd: home,
  windowsHide: true,
});
const pending = new Map();
let seq = 0;
proc.stderr.on("data", () => {});
proc.on("error", (e) => {
  throw e;
});
const lines = createInterface({ input: proc.stdout });
lines.on("line", (l) => {
  const msg = JSON.parse(l);
  const cb = pending.get(msg.id);
  if (cb) {
    pending.delete(msg.id);
    if (msg.error) cb.reject(Error(JSON.stringify(msg.error)));
    else cb.resolve(msg.result);
  }
});
function rpc(method, params) {
  return new Promise((resolve, reject) => {
    const id = ++seq;
    pending.set(id, { resolve, reject });
    proc.stdin.write(JSON.stringify({ id, method, params }) + "\n");
  });
}
const watchdog = setTimeout(() => {
  proc.stdin.end();
  throw Error("Codex probe timeout");
}, 25000);
try {
  await rpc("initialize", {
    clientInfo: {
      name: "workpartner_probe",
      title: "WorkPartner Probe",
      version: "0.1.0",
    },
  });
  proc.stdin.write('{"method":"initialized"}\n');
  const ids = [];
  for (let i = 0; i < 2; i++) {
    const { thread } = await rpc("thread/start", {
      cwd: home,
      ephemeral: false,
      sandbox: "read-only",
    });
    ids.push(thread.id);
    await rpc("thread/name/set", {
      threadId: thread.id,
      name: "WorkPartner test",
    });
  }
  assert.notEqual(...ids);
  for (const id of ids) {
    const { thread } = await rpc("thread/read", {
      threadId: id,
      includeTurns: false,
    });
    assert.equal(thread.id, id);
    const resumed = await rpc("thread/resume", { threadId: id });
    assert.equal(resumed.thread.id, id);
  }
  console.log(
    "PASS: two same-name threads in isolated CODEX_HOME, read and resume by ID. No turn started.",
  );
} finally {
  clearTimeout(watchdog);
  proc.stdin.end();
  lines.close();
}
