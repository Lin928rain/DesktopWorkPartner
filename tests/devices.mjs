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
    DWP_TEST_CAPTURE: "two-panels",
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
  // Exercise the GDI-to-JPEG pipeline with a two-panel memory DC only.
  await c.main.evaluate(() => {
    window.pickCount = 0;
    navigator.mediaDevices.getDisplayMedia = async () => {
      window.pickCount++;
      throw Error("Browser picker must not be invoked");
    };
  });
  await card.getByText("申请观看").click();
  await c.main.getByText("允许观看全部屏幕").click();
  const preview = ui.locator(".viewer img");
  await preview.waitFor();
  const pixels = await preview.evaluate(async (img) => {
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = img.naturalWidth;
    canvas.height = img.naturalHeight;
    const ctx = canvas.getContext("2d");
    ctx.drawImage(img, 0, 0);
    return [
      canvas.width,
      canvas.height,
      ctx.getImageData(20, 40, 1, 1).data[0],
      ctx.getImageData(canvas.width - 20, 40, 1, 1).data[0],
    ];
  });
  assert.deepEqual(pixels, [1920, 720, 0, 255]);
  assert.equal(await c.main.evaluate(() => window.pickCount), 0);
  console.log(
    "native GDI two-panel composition and JPEG pixels passed without browser picker",
  );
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
    await c.main.getByText("允许观看全部屏幕").click();
    await delivered;
    assert.equal(readFileSync(capture)[0], 255);
    await until(async () => !(await c.api("snapshot")).screen);
    console.log(
      "agent request denied by default, explicit approval and one-frame stop passed",
    );
  }
  await c.main.locator("aside button").filter({ hasText: "设备连接" }).click();
  const host = c.main.locator(".paired");
  await host.getByText("访问权限").click();
  const select = host.getByLabel("访问对象");
  const screen = host.getByRole("group", { name: "观看屏幕" });
  const files = host.getByRole("group", { name: "共享目录" });
  async function choose(group, text) {
    const btn = group.getByText(text, { exact: true });
    await btn.click();
    await until(
      async () => (await btn.getAttribute("aria-pressed")) === "true",
    );
  }
  await select.selectOption("*");
  await choose(files, "禁止");
  assert.throws(() => request("list"));
  await select.selectOption("art");
  await choose(files, "只读");
  assert.equal(request("read", "资料/demo.txt").text, "from UI");
  assert.throws(() => request("mkdir", "unauthorized"));
  assert.throws(() => a.cli("remote", "peer2", "list"));
  await card.getByText("对端文件").click();
  await card.getByText("新建文本").waitFor();
  await choose(screen, "禁止");
  await select.selectOption("user");
  await choose(screen, "自动放行");
  const duration = host.getByLabel("放行时长");
  assert.equal(await duration.inputValue(), "60");
  await duration.selectOption({ label: "无限制" });
  await c.main.screenshot({ path: resolve(".build/access.png") });
  await host.getByText("开启全屏放行").click();
  await c.main.getByText("结束自动放行").waitFor();
  await c.main
    .locator(".share-banner")
    .getByText(/放行时长无限制/)
    .waitFor();
  await host.getByText(/放行时长无限制/).waitFor();
  assert.equal((await c.api("snapshot")).access.sources[0].expires, null);
  const capture = join(base, "automatic.jpg");
  assert.throws(() => request("watch", "--file", capture));
  for (let i = 0; i < 2; i++) {
    await card.getByText("申请观看").click();
    await ui.locator(".viewer img").waitFor();
    await c.dock
      .locator(".notch .sign .iris-pair")
      .first()
      .waitFor({ state: "attached", timeout: 6000 });
    const active = await c.api("snapshot");
    assert.equal(active.screen.source, active.access.sources[0].id);
    if (!i) await card.getByText("结束观看").click();
    else await c.main.getByText("结束自动放行").click();
    await until(async () => !(await c.api("snapshot")).screen);
    await ui.locator(".viewer").waitFor({ state: "detached" });
  }
  assert.equal(await c.main.evaluate(() => window.pickCount), 0);
  assert.equal((await c.api("snapshot")).access.sources.length, 0);
  console.log(
    "file ACL, desktop auto grant reuse, agent isolation and source revocation passed",
  );
  await card.getByText("申请观看").click();
  await c.main.getByText("拒绝", { exact: true }).click();
  await ui.locator(".viewer").waitFor({ state: "detached" });
  await select.selectOption("art");
  await choose(screen, "自动放行");
  await duration.selectOption("15");
  await host.getByText("开启全屏放行").click();
  await c.main.getByText("结束自动放行").waitFor();
  const remaining =
    (await c.api("snapshot")).access.sources[0].expires - Date.now();
  assert.ok(remaining > 14 * 60000 && remaining <= 15 * 60000);
  request("watch", "--file", capture);
  assert.equal(readFileSync(capture)[0], 255);
  await until(async () => !(await c.api("snapshot")).screen);
  assert.equal((await c.api("snapshot")).access.sources.length, 1);
  await choose(screen, "每次询问");
  await c.main.getByText("结束自动放行").waitFor({ state: "detached" });
  assert.equal((await c.api("snapshot")).access.sources.length, 0);
  console.log(
    "fallback prompt, automatic agent frame and revocation on policy change passed",
  );
  await host.getByText("管理本机共享").click();
  await host.getByText("停止共享").click();
  await host.getByLabel("首次开放给").selectOption("art");
  assert.throws(() => request("list"));
  await c.main
    .locator("aside button")
    .filter({ hasText: "成员与互动" })
    .click();
  await c.main
    .locator(".profiles button.member")
    .filter({ hasText: "art · 本机" })
    .click();
  const personal = c.main.locator(".profiles .access-panel");
  await choose(personal.getByRole("group", { name: "观看屏幕" }), "自动放行");
  await personal.getByLabel("放行时长").selectOption({ label: "无限制" });
  await personal.getByText("开启全屏放行").click();
  await c.main.getByText("结束自动放行").waitFor();
  assert.equal((await c.api("snapshot")).access.sources[0].expires, null);
  const local = join(base, "local-auto.jpg");
  c.cli("--as", "art", "remote", "local", "watch", "--file", local);
  assert.equal(readFileSync(local)[0], 255);
  await c.main.getByText("结束自动放行").click();
  await until(async () => !(await c.api("snapshot")).access.sources.length);
  console.log(
    "unshare, initial audience selector and local agent preauthorization passed",
  );
  await a.api("link", { mode: "off", value: "peer2" });
  assert.equal(a.cli("devices").length, 1);
  assert.equal(a.cli("find", "peer/art").length, 1);
  assert.equal(await c.main.evaluate(() => window.pickCount), 0);
  console.log("synthetic share / stop and independent disconnect passed");
} finally {
  for (const i of instances) {
    await i.browser?.close().catch(() => {});
    if (i.child.exitCode == null) i.child.kill();
  }
}
