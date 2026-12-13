import { spawn, execFileSync } from "node:child_process";
import { join } from "node:path";
import readline from "node:readline";
import assert from "node:assert/strict";
export async function testQueue(env, main, cli) {
  const home = env.CODEX_HOME;
  const path = execFileSync(
    "powershell.exe",
    [
      "-NoProfile",
      "-Command",
      "(Get-AppxPackage OpenAI.Codex).InstallLocation",
    ],
    { encoding: "utf8", windowsHide: true },
  ).trim();
  assert.ok(path);
  const core = join(path, "app/resources/codex.exe");
  let turns = 0;
  async function server(fn) {
    const proc = spawn(
      core,
      [
        "app-server",
        "--listen",
        "stdio://",
        "-c",
        'openai_base_url="http://127.0.0.1:1/v1"',
      ],
      { env, cwd: home, windowsHide: true, stdio: ["pipe", "pipe", "ignore"] },
    );
    const exit = new Promise((r) => proc.on("exit", r));
    const timeout = setTimeout(() => {
      proc.kill();
      console.error("timeout");
      process.exit(1);
    }, 15000);
    const q = new Map();
    let i = 0;
    readline.createInterface({ input: proc.stdout }).on("line", (line) => {
      const a = JSON.parse(line);
      if (a.method === "turn/started") turns++;
      const cb = q.get(a.id);
      if (cb) {
        q.delete(a.id);
        a.error
          ? cb.reject(new Error(JSON.stringify(a.error).slice(0, 260)))
          : cb.fulfill(a.result);
      }
    });
    function rpc(method, params) {
      let id = ++i;
      return new Promise((fulfill, reject) => {
        q.set(id, { fulfill, reject });
        proc.stdin.write(JSON.stringify({ id, method, params }) + "\n");
      });
    }
    try {
      await rpc("initialize", {
        clientInfo: { name: "wp_probe", title: "isolated", version: "0.1.0" },
        capabilities: { experimentalApi: true },
      });
      proc.stdin.write('{"method":"initialized"}\n');
      await fn(rpc);
    } finally {
      proc.stdin.end();
      await exit;
      clearTimeout(timeout);
    }
  }

  const ids = [];
  await server(async (rpc) => {
    for (let j = 0; j < 2; j++) {
      const { thread } = await rpc("thread/start", {
        cwd: home,
        ephemeral: false,
        sandbox: "read-only",
      });
      ids.push(thread.id);
      await rpc("thread/name/set", {
        threadId: thread.id,
        name: "WorkPartner isolated test",
      });
    }
    assert.notEqual(...ids);
    console.log("created 2 isolated same-name threads; no turns");
  });

  const section = main.locator(".codex-binding");
  await section.locator("summary").click();
  // Empty no-turn fixtures are omitted from ordinary thread/list.
  await section.getByLabel("搜索 Codex 会话").fill(ids[0]);
  await section.getByText("读取本机会话").click();
  const pick = section.getByLabel("Codex 会话", { exact: true });
  await pick.selectOption(ids[0], { timeout: 22000 }).catch(async (e) => {
    console.error(await section.innerText());
    throw e;
  });
  await section.getByText("绑定并启用").click();
  await section.getByText("解除绑定").waitFor();
  const sent = cli(
    "--as",
    "claude",
    "send",
    "--to",
    "codex",
    "--text",
    "MUST_NOT_BE_IN_PROMPT",
  );
  await section.getByText(/已入原生队列/).waitFor({ timeout: 27000 });
  await section.getByText("解除绑定").click();
  await section.getByText("Codex 原生队列 · 实验功能").waitFor();
  await server(async (rpc) => {
    const rows = await Promise.all(
      ids.map(
        async (threadId) => (await rpc("thread/queue/list", { threadId })).data,
      ),
    );
    assert.deepEqual(
      rows.map((x) => x.length),
      [1, 0],
    );
    const payload = JSON.stringify(rows[0]);
    assert.ok(
      payload.includes("read " + sent.id) &&
        payload.includes(ids[0]) &&
        !payload.includes("MUST_NOT_BE_IN_PROMPT"),
    );
    assert.ok(
      (
        await rpc("thread/queue/delete", {
          threadId: ids[0],
          queuedSubmissionId: rows[0][0].id,
        })
      ).deleted,
    );
  });
  assert.equal(turns, 0);
  console.log(
    "PASS: same-name Codex queues [1,0], test item removed, no turns",
  );
}
