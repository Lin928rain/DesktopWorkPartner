import { useState } from "react";
import { Monitor, Folder, Timer } from "lucide-react";
import { call, refresh, showError, online, Snapshot, time } from "./shared";

export const displayFolder = (folder: string) =>
  folder.startsWith("\\\\?\\") ? folder.slice(4) : folder;

const prepared = new Map<string, MediaStream>();
export function preparedStream(id: string) {
  const stream = prepared.get(id);
  if (!stream || !stream.active) throw Error("分享源已关闭");
  return stream;
}
export async function pickScreen() {
  if (!navigator.mediaDevices?.getDisplayMedia)
    throw Error("当前 WebView2 不支持选择屏幕，请升级运行时");
  return navigator.mediaDevices.getDisplayMedia({
    video: { frameRate: 2 },
    audio: false,
  });
}
export function stopSource(id: string) {
  const stream = prepared.get(id);
  prepared.delete(id);
  stream?.getTracks().forEach((track) => track.stop());
  void call("source_stop", { id }).catch(showError).finally(refresh);
}
window.addEventListener("pagehide", () => {
  for (const id of prepared.keys()) stopSource(id);
});

async function prepare(
  slot: string,
  device: string,
  minutes: number,
  screen: Record<string, string>,
) {
  const stream = await pickScreen();
  const track = stream.getVideoTracks()[0];
  try {
    track.enabled = false;
    const id = await call<string>("source_start", {
      slot,
      device,
      minutes,
      screen,
    });
    prepared.set(id, stream);
    const timer = window.setInterval(() => {
      if (!prepared.has(id)) return clearInterval(timer);
      void call("source_live", { id }).catch(() => stopSource(id));
    }, 2000);
    track.onended = () => stopSource(id);
    if (!stream.active) stopSource(id);
    refresh();
  } catch (e) {
    stream.getTracks().forEach((t) => t.stop());
    throw e;
  }
}
export function AutoBanners({ s }: { s: Snapshot }) {
  return (
    <>
      {s.access.sources.map((g) => {
        const name =
          g.slot === "local"
            ? "本机"
            : s.peers.find((p) => p.id === g.device)?.name || g.slot;
        return (
          <div className="sheet share-banner row wrap" key={g.id}>
            <Timer />
            <div className="grow">
              <strong>
                {name} ·{" "}
                {s.screen?.source === g.id
                  ? "正在分享画面"
                  : "画面自动放行待命"}
              </strong>
              <small>
                {prepared.get(g.id)?.getVideoTracks()[0]?.label || "所选画面"} ·
                {g.expires === null
                  ? "放行时长无限制"
                  : "至 " + time(g.expires)}
              </small>
            </div>
            <button className="warn" onClick={() => stopSource(g.id)}>
              结束自动放行
            </button>
          </div>
        );
      })}
    </>
  );
}
const titles: Record<string, string> = {
  deny: "禁止",
  read: "只读",
  write: "读写",
  ask: "每次询问",
  auto: "自动放行",
};
export function AccessPanel({
  s,
  slot,
  fixed,
}: {
  s: Snapshot;
  slot: string;
  fixed?: string;
}) {
  const [selected, select] = useState("user"),
    [minutes, duration] = useState(60),
    [busy, wait] = useState(false);
  const actor = fixed || selected;
  const local = slot === "local",
    peer = s.peers.find((p) => p.slot === slot),
    device = local ? s.device : peer?.id;
  const rules = s.access.rules[slot];
  if (!device || !rules) return null;
  const members = s.agents.filter((a) =>
    local ? !a.id.includes("/") : a.id.startsWith(slot + "/"),
  );
  const individual = actor !== "*" && actor !== "user";
  if (
    individual &&
    !members.some((a) => a.id === (local ? actor : slot + "/" + actor))
  )
    return (
      <button onClick={() => select("user")}>成员已离开，返回用户权限</button>
    );
  const source = s.access.sources.find((g) => g.slot === slot);
  const auto = Object.entries(rules.screen)
    .filter(([, v]) => v === "auto")
    .map(([id]) =>
      id === "user" ? "对端用户" : id === "*" ? "所有继承默认值的 Agent" : id,
    );
  async function run(fn: () => Promise<void>) {
    wait(true);
    try {
      await fn();
      refresh();
    } catch (e) {
      if ((e as Error)?.name !== "NotAllowedError") showError(e);
    } finally {
      wait(false);
    }
  }
  function choices(resource: "screen" | "files", levels: string[]) {
    const group = rules[resource],
      files = resource === "files";
    const cap = peer?.write ? "write" : "read";
    const fallback =
      actor === "user"
        ? files
          ? cap
          : "ask"
        : (group["*"] ?? (files ? cap : "deny"));
    const active = Object.hasOwn(group, actor)
      ? group[actor]
      : individual
        ? "inherit"
        : fallback;
    return (
      <div
        className="row wrap permission-line"
        role="group"
        aria-label={files ? "共享目录" : "观看屏幕"}
      >
        <strong className="row grow">
          {files ? <Folder /> : <Monitor />}
          {files ? "共享目录" : "观看屏幕"}
        </strong>
        <div className="row wrap levels">
          {(individual ? ["inherit", ...levels] : levels).map((level) => (
            <button
              type="button"
              key={level}
              aria-pressed={active === level}
              disabled={busy || (level === "write" && !peer?.write)}
              onClick={() =>
                active !== level &&
                run(() =>
                  call("access", {
                    slot,
                    device,
                    actor,
                    resource,
                    level,
                    share: files ? peer?.share : undefined,
                  }),
                )
              }
            >
              {level === "inherit"
                ? "继承 · " + titles[fallback]
                : titles[level]}
            </button>
          ))}
        </div>
      </div>
    );
  }
  return (
    <section className="access-panel">
      {!fixed && (
        <div className="row wrap">
          <strong className="grow">谁能访问本机</strong>
          <select
            aria-label="访问对象"
            value={actor}
            disabled={busy}
            onChange={(e) => select(e.target.value)}
          >
            <option value="user">对端桌面用户</option>
            <option value="*">此设备所有 Agent · 默认</option>
            {members.map((a) => (
              <option key={a.id} value={a.id.split("/")[1]}>
                {a.name} · {a.id.split("/")[1]}
              </option>
            ))}
          </select>
        </div>
      )}
      {choices("screen", ["deny", "ask", "auto"])}
      {source && (
        <small>修改观看权限会立即结束这台设备的画面分享和自动放行。</small>
      )}
      {!!auto.length && (
        <div className="auto-setup">
          <strong>自动放行对象 · {auto.join("、")}</strong>
          {source ? (
            <small>
              {source.expires === null
                ? "放行时长无限制"
                : "自动放行至 " + time(source.expires)}
              ，可在主界面顶部随时结束。
            </small>
          ) : (
            <>
              <small>
                先选择窗口或屏幕，期间可反复观看，每次最多 60 秒。
                {minutes === 0
                  ? "不限时长，仅本次分享有效。"
                  : "未选择或到期后改为每次询问。"}
                关闭主窗口或断线会结束放行。待命时系统可能仍显示分享提示。
              </small>
              <div className="row wrap">
                <select
                  aria-label="放行时长"
                  value={minutes}
                  onChange={(e) => duration(+e.target.value)}
                >
                  <option value="15">15 分钟</option>
                  <option value="60">1 小时</option>
                  <option value="240">4 小时</option>
                  <option value="1440">24 小时</option>
                  <option value="0">无限制</option>
                </select>
                <button
                  className="primary"
                  disabled={busy || (!local && !online(peer))}
                  onClick={() =>
                    run(() => prepare(slot, device, minutes, rules.screen))
                  }
                >
                  选择自动分享内容
                </button>
              </div>
            </>
          )}
        </div>
      )}
      {peer?.share ? (
        <>
          {choices("files", ["deny", "read", "write"])}
          <small>
            {displayFolder(peer.share)} ·{" "}
            {peer.write ? "最高可读写" : "仅开放只读"}
            ，允许的操作直接执行。
          </small>
        </>
      ) : (
        !local && (
          <small>尚未共享本机目录。选定目录后，可单独设置读写权限。</small>
        )
      )}
      <small>
        设置即时生效。{!local && "成员身份由对端设备上报，仅对可信设备放行。"}
        单独设置优先于 Agent 默认值。
      </small>
    </section>
  );
}
