import { chromium } from "playwright-core";
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, existsSync } from "node:fs";
import { resolve, join } from "node:path";
import { createServer } from "node:net";
import { setTimeout as pause } from "node:timers/promises";
import assert from "node:assert/strict";
const bin = resolve(process.env.DWP_TEST_BIN || "src-tauri/target/release");
mkdirSync(".build", { recursive: true });
const home = mkdtempSync(resolve(".build/desktop-"));
const temp = createServer();
await new Promise((cb) => temp.listen(0, "127.0.0.1", cb));
const port = temp.address().port;
await new Promise((cb) => temp.close(cb));
const env = {
  ...process.env,
  COMPUTERNAME: "Studio",
  DWP_HOME: home,
  CODEX_HOME: join(home, "codex"),
  OPENAI_BASE_URL: "http://127.0.0.1:1/v1",
  WEBVIEW2_USER_DATA_FOLDER: join(home, "webview"),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=" + port,
};
mkdirSync(env.CODEX_HOME);
for (const k of Object.keys(env))
  if (/KEY|TOKEN|CODEX_THREAD_ID|CODEX_SESSION_ID/.test(k)) delete env[k];
const cli = (...args) =>
  JSON.parse(
    execFileSync(join(bin, "dwp.exe"), args, {
      env,
      encoding: "utf8",
      windowsHide: true,
    }),
  );
assert.deepEqual(cli("find"), []);
function seed() {
  for (const [id, name, role] of [
    ["claude", "Claude Code", "前端 · 动效设计"],
    ["agy", "Antigravity", "调研 · 创意构思"],
  ])
    cli("register", id, "--name", name, "--role", role);
  const id = cli(
    "--as",
    "codex",
    "--session",
    "demo-a",
    "notify",
    "--text",
    "上传测试通过，可以合并补丁吗？",
    "--attach",
    "icon.svg",
  ).id;
  cli("--as", "claude", "task", "复查侧栏动画与草稿恢复");
  cli("--as", "codex", "task", "检查跨设备消息投递");
  cli("--as", "claude", "notify", "--text", "回复层已经调整，想先看哪一版？");
  cli("--as", "agy", "notify", "--text", "我整理了三组新的交互参考。");
  return id;
}
console.log(home);
const child = spawn(join(bin, "workpartner.exe"), ["--tray"], {
  env,
  windowsHide: true,
  stdio: "pipe",
});
child.stderr.on("data", (data) => console.error(String(data)));
let browser;
try {
  for (let i = 0; i < 60; i++) {
    if (child.exitCode != null) throw Error("启动失败或已有实例运行");
    try {
      const res = await fetch("http://127.0.0.1:" + port + "/json/list");
      const pages = await res.json();
      if (pages.filter((p) => p.url.includes("tauri.localhost")).length >= 2)
        break;
    } catch {}
    await pause(250);
  }
  browser = await chromium.connectOverCDP("http://127.0.0.1:" + port, {
    timeout: 4500,
  });
  const pages = browser.contexts().flatMap((c) => c.pages());
  console.log(pages.map((p) => p.url()));
  const main = pages.find(
    (p) => !p.url().includes("?dock") && p.url().includes("tauri.localhost"),
  );
  const dock = pages.find((p) => p.url().includes("?dock"));
  for (const page of [main, dock]) {
    page.setDefaultTimeout(3500);
    page.on("pageerror", (e) => console.error("pageerror", e));
    page.on("console", (m) => {
      if (m.type() === "error") console.log(m.text());
    });
  }
  await pause(700);
  console.log("main", await main.locator("body").innerText());
  console.log("dock", await dock.locator("body").innerText());
  const shot = async (p, name) => {
    await pause(400);
    await p.screenshot({
      path: resolve(".build/" + name + ".png"),
      timeout: 4000,
    });
  };
  await main.locator(".desktop").waitFor({ state: "attached" });
  await main.getByText("还没有协作成员").waitFor();
  await shot(main, "empty");
  await main.getByText("添加本机成员").click();
  const catalog = cli("clients");
  assert.equal(catalog.length, 33);
  assert.equal(catalog.filter((c) => c.skill).length, 17);
  await main.locator(".presets").getByText("Codex", { exact: true }).click();
  await shot(main, "add-client");
  assert.deepEqual(cli("find"), []);
  await main.locator("input[name=role]").fill("后端 · 工程排查");
  await main.getByText("保存成员").click();
  await main
    .locator(".profiles .member")
    .getByText("Codex", { exact: true })
    .waitFor();
  assert.deepEqual(
    cli("find").map((a) => a.id),
    ["codex"],
  );
  const id = seed();
  await main.locator("aside button").filter({ hasText: "工作台" }).click();
  await main.getByText("2 项工作进行中").waitFor();
  await pause(900);
  await shot(main, "home");
  await dock.locator(".notch").hover();
  await dock.locator(".overview").waitFor();
  await shot(dock, "dock");
  await dock.getByText("上传测试通过", { exact: false }).click();
  await dock.locator(".pill").click();
  await dock.locator("textarea").fill("保留未发的回复");
  await shot(dock, "reply");
  const shade = await dock.locator(".overview").evaluate((el) => ({
    filter: getComputedStyle(el).filter,
    shade: getComputedStyle(el.firstElementChild, "::after").backgroundColor,
    opacity: getComputedStyle(el).opacity,
  }));
  assert.equal(shade.filter, "none");
  assert.equal(shade.opacity, "1");
  assert.notEqual(shade.shade, "rgba(0, 0, 0, 0)");
  await dock.locator("textarea").press("Escape");
  await dock.getByText("上传测试通过", { exact: false }).click();
  await dock.locator(".pill").click();
  assert.equal(await dock.locator("textarea").inputValue(), "保留未发的回复");
  await dock.locator(".compose .primary").click();
  await pause(500);
  assert.equal(cli("--as", "codex", "--session", "demo-b", "inbox").length, 0);
  assert.equal(
    cli("--as", "codex", "--session", "demo-a", "inbox")[0].parent,
    id,
  );
  await dock.getByText("退出回复").click();
  await dock
    .locator(".overview .sheet .member")
    .filter({ hasText: "Codex" })
    .click();
  await dock.getByText("退出编辑").waitFor();
  await shot(dock, "direct");
  const [parent, box] = await Promise.all([
    dock.locator(".float").boundingBox(),
    dock.locator(".compose").boundingBox(),
  ]);
  assert.ok(
    box.width > parent.width &&
      box.x > 0 &&
      box.y + box.height < (await dock.evaluate(() => innerHeight)),
  );
  await dock.getByText("退出编辑").click();
  await dock.locator('[title="收起全部"]').click();
  await pause(500);
  await main.getByText("外观与停靠", { exact: true }).click();
  await shot(main, "appearance");
  const eyes = main.locator(".iris-editor");
  const option = main.getByLabel("眼睛样式成员");
  await option.selectOption("codex");
  await eyes.getByLabel("上传眼眶").setInputFiles("src-tauri/icons/icon.png");
  await eyes.locator("img").nth(1).waitFor();
  await eyes.getByRole("button", { name: "右眼", exact: true }).click();
  await eyes.getByRole("button", { name: "瞳孔", exact: true }).click();
  await eyes.getByLabel("上传瞳孔").setInputFiles("src-tauri/icons/icon.png");
  await eyes.locator("img").nth(2).waitFor();
  await eyes.getByLabel("瞳孔水平偏移").press("ArrowRight");
  await eyes.getByText("保存样式").click();
  await eyes.getByText("眼睛样式已保存").waitFor();
  await eyes.screenshot({ path: resolve(".build/eyes.png") });
  await option.selectOption("claude");
  await eyes.getByText("试戴 5 秒").waitFor();
  assert.equal(await eyes.locator("img").count(), 0);
  await option.selectOption("codex");
  await eyes.locator("img").nth(2).waitFor();
  await eyes.getByText("试戴 5 秒").click();
  await dock.locator(".iris-pair img").nth(2).waitFor();
  assert.equal(await dock.locator(".iris-pair img").count(), 3);
  assert.match(
    await dock.locator(".iris-pair img").last().getAttribute("style"),
    /translate\(2px/,
  );
  await pause(420);
  await dock
    .locator(".notch")
    .screenshot({ path: resolve(".build/eye-notch.png") });
  await dock
    .locator(".iris-pair")
    .waitFor({ state: "detached", timeout: 6500 });
  await pause(500);
  const size = main.locator(".rim-settings select").first();
  const notch = dock.locator(".notch");
  assert.equal(await notch.locator(".notch-rim polygon").count(), 0);
  const before = await notch.boundingBox();
  await size.selectOption("3");
  await dock
    .locator('.notch-rim polyline[stroke-width="6"]')
    .waitFor({ state: "attached", timeout: 4500 });
  assert.deepEqual(await notch.boundingBox(), before);
  await main.locator(".rim-settings select").last().selectOption("75");
  await main.getByLabel("刘海描边").fill("#d88355");
  await dock
    .locator('.notch-rim polyline[stroke="#d88355"]')
    .waitFor({ state: "attached", timeout: 4500 });
  // The open outline must touch only the two corners of the screen edge.
  assert.equal(
    await notch
      .locator(".notch-rim polyline")
      .evaluate((p) =>
        p.isPointInStroke(
          new DOMPoint(p.ownerSVGElement.viewBox.baseVal.width / 2, 0),
        ),
      ),
    false,
  );
  await notch.hover();
  await dock.locator(".overview").waitFor();
  await shot(dock, "bold-rim");
  await dock.locator('[title="收起全部"]').click();
  await main.getByText("恢复默认").click();
  await dock
    .locator('.notch-rim polyline[stroke-width="2"][stroke="currentColor"]')
    .waitFor({ state: "attached", timeout: 4500 });
  await main.locator("select").nth(1).selectOption("r");
  await dock.locator(".notch.edge-r").waitFor();
  await main.locator("select").nth(1).selectOption("l");
  await pause(1800);
  await dock.locator(".notch.edge-l").waitFor();
  await main.getByText("成员与互动", { exact: true }).click();
  await shot(main, "members");
  if (process.env.DWP_QUEUE_TEST) {
    const { testQueue } = await import("./queue.mjs");
    await main
      .locator(".profiles .member")
      .filter({ hasText: "Codex" })
      .click();
    await testQueue(env, main, cli);
  }
  await main.getByText("添加本机成员", { exact: true }).click();
  await main.getByLabel("搜索客户端").fill("cursor");
  await main.locator(".presets").getByText("Cursor", { exact: true }).click();
  await main.locator("input[name=id]").fill("cursor-work");
  await main.getByText("保存成员").click();
  await main.locator(".receiver").getByText("导出专属 Skill").click();
  await main.getByText(/已导出，可在客户端/).waitFor();
  const { readFileSync } = await import("node:fs");
  assert.match(
    readFileSync(join(home, "skills/cursor-work/workpartner/SKILL.md"), "utf8"),
    /--as cursor-work inbox/,
  );
  const receiver = main.locator(".receiver .codex-binding");
  await receiver.locator("summary").click();
  await receiver.getByLabel("目标会话 ID").fill("session-choice");
  await receiver.getByText("绑定并启用").click();
  await receiver.getByText("解除绑定").waitFor();
  const message = cli(
    "--as",
    "claude",
    "send",
    "--to",
    "cursor-work",
    "--text",
    "not_a_command",
  );
  await receiver.getByText(/已进入插件或回调队列/).waitFor({ timeout: 8000 });
  const hook = (id) =>
    execFileSync(join(bin, "dwp.exe"), ["--completion-hook", "cursor"], {
      env,
      encoding: "utf8",
      windowsHide: true,
      input: JSON.stringify({
        conversation_id: id,
        generation_id: "1",
        status: "completed",
        hook_event_name: "stop",
        workspace_roots: ["/work"],
      }),
    });
  assert.ok(!hook("another").includes(message.id));
  const answer = hook("session-choice");
  assert.ok(
    answer.includes(message.id) && !answer.includes("not_a_command"),
    answer,
  );
  assert.ok(!hook("session-choice").includes(message.id));
  assert.ok(cli("sessions", "cursor").some((x) => x.id === "session-choice"));
  await receiver.getByText("解除绑定").click();
  await receiver.getByText("读取本机会话").waitFor({ state: "attached" });
  await main.locator("aside button").filter({ hasText: "接入指南" }).click();
  await main.locator(".client-list>div").nth(32).waitFor();
  await shot(main, "clients");
  assert.equal(await main.locator(".client-list .brand").count(), 33);
  const failures = await main
    .locator(".client-list .brand")
    .evaluateAll(async (logos) => {
      const bad = [];
      for (const logo of logos) {
        const image = logo.querySelector("img") || new Image();
        if (!image.src)
          image.src = getComputedStyle(logo.querySelector("i")).maskImage.slice(
            5,
            -2,
          );
        try {
          await image.decode();
        } catch {
          bad.push(logo.dataset.brand);
        }
      }
      return bad;
    });
  assert.deepEqual(failures, []);
  console.log("33 brand images decoded");
  await main.locator("aside button").filter({ hasText: "设备连接" }).click();
  await main.getByText("添加局域网设备").waitFor();
  await shot(main, "links");
  await main.locator("aside button").filter({ hasText: "版本更新" }).click();
  await main.locator(".versions").waitFor();
  const pref = main.locator(".auto-check input");
  await pref.uncheck();
  await main.getByText("工作台", { exact: true }).first().click();
  await main.locator("aside button").filter({ hasText: "版本更新" }).click();
  assert.equal(await pref.isChecked(), false);
  await shot(main, "versions");
  console.log("Desktop smoke tests passed");
} finally {
  if (browser) await browser.close();
  if (child.exitCode == null) child.kill();
}
