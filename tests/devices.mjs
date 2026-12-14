import { chromium } from "playwright-core";
import { spawn, execFileSync } from "node:child_process";
import {
  mkdtempSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
  realpathSync,
} from "node:fs";
import { resolve, join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { createServer } from "node:net";
import { setTimeout as pause } from "node:timers/promises";
import assert from "node:assert/strict";
const bin = resolve(process.env.DWP_TEST_BIN || "src-tauri/target/release");
mkdirSync(".build", { recursive: true });
const base = mkdtempSync(resolve(".build/net-"));
const instances = [];
async function port(address = "127.0.0.1") {
  const s = createServer();
  await new Promise((cb) => s.listen(0, address, cb));
  const p = s.address().port;
  await new Promise((cb) => s.close(cb));
  return p;
}
async function until(fn) {
  for (let i = 0; i < 60; i++) {
    if (await fn()) return;
    await pause(300);
  }
  throw Error("Timed out " + fn);
}
async function instance(name) {
  const home = join(base, name),
    p = await port();
  const env = {
    ...process.env,
    DWP_HOME: home,
    COMPUTERNAME: name,
    CODEX_HOME: join(home, "codex"),
    WEBVIEW2_USER_DATA_FOLDER: join(home, "webview"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=" + p,
  };
  mkdirSync(env.CODEX_HOME, { recursive: true });
  for (const k of Object.keys(env))
    if (/KEY|TOKEN|CODEX_THREAD_ID|CODEX_SESSION_ID/.test(k)) delete env[k];
  const cli = (...args) =>
    JSON.parse(
      execFileSync(join(bin, "dwp.exe"), args, {
        env,
        windowsHide: true,
        encoding: "utf8",
        stdio: ["pipe", "pipe", "pipe"],
        timeout: 37000,
      }),
    );
  cli("register", "art", "--name", "Design", "--role", name + " 插画");
  const child = spawn(join(bin, "workpartner.exe"), ["--tray"], {
    env,
    windowsHide: true,
    stdio: "ignore",
  });
  const item = { child, cli, home };
  instances.push(item);
  const url = "http://127.0.0.1:" + p;
  await until(async () => {
    try {
      return (
        (await (await fetch(url + "/json/list")).json()).filter((x) =>
          x.url.includes("tauri.localhost"),
        ).length === 2
      );
    } catch {
      return false;
    }
  });
  item.browser = await chromium.connectOverCDP(url);
  const pages = item.browser.contexts().flatMap((c) => c.pages());
  const main = pages.find(
    (x) => x.url().includes("tauri.localhost") && !x.url().includes("?dock"),
  );
  main.on("pageerror", (e) => console.log("error", e));
  main.setDefaultTimeout(10000);
  await main.locator("aside").waitFor();
  const api = (action, data = {}) =>
    main.evaluate(
      ([action, data]) =>
        window.__TAURI_INTERNALS__.invoke("call", { action, data }),
      [action, data],
    );
  Object.assign(item, {
    main,
    api,
    dock: pages.find((x) => x.url().includes("?dock")),
  });
  await api("set_client", { agent: "art", client: "openclaw" });
  return item;
}
try {
  const a = await instance("A"),
    b = await instance("B"),
    c = await instance("C");
  for (const other of [b, c]) {
    // Only the paired transport uses the optional interface. Keep CDP on loopback.
    const address = (other === c && process.env.DWP_TEST_IPV4) || "127.0.0.1";
    const pair = await a.api("link", {
      mode: "host",
      value: address + ":" + (await port(address)),
    });
    await other.api("link", { mode: "join", value: pair });
  }
  await until(() => a.cli("find").length === 3);
  assert.equal(a.cli("find", "peer2/art")[0].client, "openclaw");
  const task = a.cli(
    "--as",
    "art",
    "--session",
    "test-id",
    "delegate",
    "--role",
    "C 插画",
    "--text",
    "check",
  );
  assert.equal(task.to, "peer2/art");
  await until(() => c.cli("--as", "art", "inbox").length === 1);
  assert.equal(b.cli("--as", "art", "inbox").length, 0);
  c.cli("--as", "art", "report", task.id, "progress", "--note", "测试中");
  await until(() => a.cli("status", task.id).report?.stage === "progress");
  assert.equal(a.cli("status", task.id).report.note, "测试中");
  assert.equal(a.cli("find", "peer2/art")[0].task, "正在处理委托");
  c.cli("--as", "art", "reply", task.id, "--text", "ok");
  await until(
    () =>
      a.cli("--as", "art", "--session", "test-id", "inbox")[0]?.text === "ok",
  );
  assert.equal(a.cli("--as", "art", "--session", "wrong", "inbox").length, 0);
  assert.equal(a.cli("status", task.id).report.stage, "replied");
  console.log(
    "three profiles, same-name routing, role, remote progress and scoped reply passed",
  );
  const root = join(base, "test-share");
  mkdirSync(root);
  // Seed only this isolated test database in place of the native directory picker.
  const db = new DatabaseSync(join(c.home, "workpartner.sqlite"));
  db.exec("PRAGMA busy_timeout=3000");
  const put = db.prepare("INSERT OR REPLACE INTO config VALUES(?,?)");
  put.run("peer_share", "\\\\?\\" + realpathSync.native(root));
  put.run("peer_write", "1");
  db.close();
  const request = (...args) => a.cli("--as", "art", "remote", "peer2", ...args);
  request("mkdir", "资料");
  const f = join(base, "input");
  writeFileSync(f, "hello");
  const version = request("put", "资料/demo.txt", "--file", f);
  assert.equal(request("read", "资料/demo.txt").text, "hello");
  writeFileSync(f, "updated");
  request("put", "资料/demo.txt", "--file", f, "--hash", version.hash);
  assert.throws(() =>
    request("put", "资料/demo.txt", "--file", f, "--hash", version.hash),
  );
  assert.throws(() => a.cli("remote", "peer", "list"));
  assert.equal(readFileSync(join(root, "资料/demo.txt"), "utf8"), "updated");
  console.log("CLI remote write / hash conflict / isolation passed");
  const ui = a.main;
  await ui.locator("aside button").filter({ hasText: "设备连接" }).click();
  const card = ui.locator(".paired").filter({ hasText: "peer2" });
  await card.getByText("对端文件").click();
  await card.getByText("资料", { exact: true }).click();
  await card.getByText("demo.txt", { exact: true }).click();
  await card.locator(".editor").fill("from UI");
  await card.getByText("保存到对端").click();
  await card.getByText("已保存至对端").waitFor();
  assert.equal(readFileSync(join(root, "资料/demo.txt"), "utf8"), "from UI");
  await ui.screenshot({ path: resolve(".build/linked.png") });
  console.log("desktop edit passed");
  const native = await c.main.evaluate(
    () => typeof navigator.mediaDevices?.getDisplayMedia,
  );
  console.log("WebView2 getDisplayMedia", native);
  // No real desktop capture. Exercise the UI and relay with a synthetic canvas.
  await c.main.evaluate(() => {
    navigator.mediaDevices.getDisplayMedia = async () => {
      const canvas = document.createElement("canvas");
      canvas.width = 360;
      canvas.height = 200;
      const ctx = canvas.getContext("2d");
      setInterval(() => {
        ctx.fillStyle = "#33cc99";
        ctx.fillRect(0, 0, 360, 200);
      }, 100);
      return canvas.captureStream(2);
    };
  });
  await card.getByText("申请观看").click();
  await c.main.getByText("选择分享内容").click();
  await ui.locator(".viewer img").waitFor();
  await c.dock
    .locator(".notch .sign .iris-pair")
    .first()
    .waitFor({ state: "attached", timeout: 6000 });
  assert.equal((await c.api("snapshot")).screen.active, true);
  await c.main.getByText("停止分享").click();
  await ui.locator(".viewer").waitFor({ state: "detached" });
  assert.equal((await c.api("snapshot")).screen, null);
  for (const [slot, source, key] of [
    ["peer2", a, "features-peer/art"],
    ["local", c, "features-art"],
  ]) {
    const capture = join(base, slot + "-agent-frame.jpg");
    assert.throws(() =>
      source.cli("--as", "art", "remote", slot, "watch", "--file", capture),
    );
    await c.api("pref", {
      key,
      value: [false, false, false, false, false, true],
    });
    const delivered = new Promise((ok, fail) => {
      const actor = spawn(
        join(bin, "dwp.exe"),
        ["--as", "art", "remote", slot, "watch", "--file", capture],
        { env: { ...process.env, DWP_HOME: source.home }, windowsHide: true },
      );
      actor.on("exit", (code) =>
        code === 0 ? ok() : fail(Error("watch " + code)),
      );
    });
    await c.main.getByText("选择分享内容").click();
    await delivered;
    assert.equal(readFileSync(capture)[0], 255);
    await until(async () => !(await c.api("snapshot")).screen);
    console.log(
      "agent request denied by default, explicit approval and one-frame stop passed",
    );
  }
  await a.api("link", { mode: "off", value: "peer2" });
  assert.equal(a.cli("devices").length, 1);
  assert.equal(a.cli("find", "peer/art").length, 1);
  console.log("synthetic share / stop and independent disconnect passed");
} finally {
  for (const i of instances) {
    await i.browser?.close().catch(() => {});
    if (i.child.exitCode == null) i.child.kill();
  }
}
