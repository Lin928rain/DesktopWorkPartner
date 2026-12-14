import { useState, useRef, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowUp,
  Check,
  Download,
  FileText,
  Folder,
  FolderPlus,
  Monitor,
  Network,
  Plus,
  RefreshCw,
  Save,
  Upload,
  X,
  ShieldCheck,
  Share2,
  Send,
} from "lucide-react";
import {
  call,
  showError,
  refresh,
  Snapshot,
  Peer,
  online,
  label,
  device,
  time,
  Msg,
} from "./shared";
import "./devices.css";
import {
  displayFolder,
  AccessPanel,
  AutoBanners,
  pickScreen,
  preparedStream,
} from "./Access";

const reports: Record<string, string> = {
  read: "已读",
  started: "已开始",
  progress: "执行中",
  completed: "已完成",
  failed: "执行失败",
  replied: "已回复",
};
export function Report({ s, id }: { s: Snapshot; id: string }) {
  const report = s.reports[id];
  return (
    <span
      title={time(report.changed)}
      className={report.stage === "failed" ? "warn" : ""}
    >
      {reports[report.stage]}
      {report.note && " · " + report.note}
    </span>
  );
}
export function Delegate({ s }: { s: Snapshot }) {
  const [role, setRole] = useState(""),
    [text, setText] = useState(""),
    [notice, set] = useState(""),
    [busy, wait] = useState(false);
  return (
    <details className="delegation">
      <summary>按特长自动委托</summary>
      <small>
        匹配角色简介中的全部关键词，优先选择空闲成员。仅发送给一人。
      </small>
      <input
        value={role}
        onChange={(e) => setRole(e.target.value)}
        placeholder="特长，例如 前端 动效"
      />
      <textarea
        rows={2}
        placeholder="要委托的任务"
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <div className="row">
        <small className="grow">{notice}</small>
        <button
          className="primary"
          disabled={!role.trim() || !text.trim() || busy}
          onClick={async () => {
            try {
              wait(true);
              const m = await call<Msg>("delegate", { role, text });
              setText("");
              set("已委托给 " + label(s, m.dest) + " · " + device(s, m.dest));
              refresh();
            } catch (e) {
              set(String(e));
            } finally {
              wait(false);
            }
          }}
        >
          <Send />
          委托
        </button>
      </div>
    </details>
  );
}

type Screen = NonNullable<Snapshot["screen"]>;
export function ShareBanner({ s }: { s: Snapshot }) {
  return (
    <>
      <AutoBanners s={s} />
      {s.screen ? <Sharing key={s.screen.id} s={s} screen={s.screen} /> : null}
    </>
  );
}
function Sharing({ screen, s }: { screen: Screen; s: Snapshot }) {
  const [busy, wait] = useState(false),
    stream = useRef<MediaStream | null>(null),
    player = useRef<HTMLVideoElement | null>(null),
    timer = useRef(0),
    alive = useRef(true);
  function close() {
    clearInterval(timer.current);
    if (player.current) player.current.srcObject = null;
    stream.current?.getTracks().forEach((t) => {
      if (screen.source) {
        t.enabled = false;
        return;
      }
      t.onended = null;
      t.stop();
    });
    stream.current = null;
  }
  function stop() {
    alive.current = false;
    close();
    void call("screen", { id: screen.id, op: "stop" })
      .catch(() => {})
      .finally(refresh);
  }
  useEffect(() => {
    alive.current = true;
    if (screen.source) void start();
    return () => {
      alive.current = false;
      close();
    };
  }, []);
  async function start() {
    wait(true);
    try {
      const src = screen.source
        ? preparedStream(screen.source)
        : await pickScreen();
      stream.current = src;
      if (!alive.current) {
        close();
        return;
      }
      if (screen.source) src.getVideoTracks()[0].enabled = true;
      else src.getVideoTracks()[0].onended = stop;
      const video = document.createElement("video");
      player.current = video;
      video.muted = true;
      video.srcObject = src;
      await video.play();
      if (!alive.current) return;
      if (!screen.source) await call("screen", { id: screen.id, op: "start" });
      refresh();
      const canvas = document.createElement("canvas");
      const draw = () => {
        if (!alive.current || !video.videoWidth) return;
        const scale = Math.min(
          1,
          1440 / video.videoWidth,
          900 / video.videoHeight,
        );
        canvas.width = video.videoWidth * scale;
        canvas.height = video.videoHeight * scale;
        canvas
          .getContext("2d")!
          .drawImage(video, 0, 0, canvas.width, canvas.height);
        void call("screen", {
          id: screen.id,
          op: "frame",
          image: canvas.toDataURL("image/jpeg", 0.8),
        }).catch(() => {
          if (alive.current) stop();
        });
      };
      if (alive.current) {
        draw();
        timer.current = window.setInterval(draw, 1200);
      }
    } catch (e) {
      if (!alive.current) return;
      stop();
      if ((e as Error).name !== "NotAllowedError") showError(e);
    }
  }
  return screen.source ? null : (
    <div className="sheet share-banner row wrap">
      <Monitor />
      <div className="grow">
        <strong>{screen.active ? "正在分享画面" : "收到观看请求"}</strong>
        <small>
          {device(s, screen.actor)} · {label(s, screen.actor)}　
          {screen.active
            ? "最多 60 秒，随时可停止"
            : "只分享所选画面，无声音或控制权。对方可以保存画面。"}
        </small>
      </div>
      <button onClick={stop} className="warn">
        {screen.active ? "停止分享" : "拒绝"}
      </button>
      {!screen.active && (
        <button className="primary" disabled={busy} onClick={start}>
          选择分享内容
        </button>
      )}
    </div>
  );
}
function remote<T = any>(slot: string, op: string, extra: object = {}) {
  return invoke<T>("remote_request", { slot, body: { op, ...extra } });
}
function Viewer({ slot, exit }: { slot: string; exit: () => void }) {
  const [image, set] = useState("");
  useEffect(() => {
    let live = true,
      id = "",
      timer = 0;
    function stop() {
      if (id) void remote(slot, "stop", { id }).catch(() => {});
    }
    async function next() {
      try {
        if (!id) id = (await remote(slot, "watch")).id;
        if (!live) {
          stop();
          return;
        }
        const result = await remote(slot, "frame", { id });
        if (!live) return;
        if (result.image?.startsWith("data:image/jpeg;base64,"))
          set(result.image);
        timer = window.setTimeout(next, 300);
      } catch (e) {
        if (live) {
          showError(e);
          exit();
        }
      }
    }
    void next();
    return () => {
      live = false;
      clearTimeout(timer);
      stop();
    };
  }, [slot]);
  return (
    <div className="viewer">
      {image ? (
        <img alt="对端选择的分享画面" src={image} />
      ) : (
        <p>正在请求画面，等待对端放行…</p>
      )}
      <button className="soft" onClick={exit}>
        结束观看
      </button>
    </div>
  );
}
type Entry = { name: string; dir: boolean; bytes: number };
type Editor = {
  name: string;
  hash?: string;
  text: string;
  source: string;
  binary?: boolean;
};
function Files({ slot }: { slot: string }) {
  const [path, change] = useState(""),
    [result, set] = useState<{ items: Entry[]; write: boolean }>(),
    [busy, wait] = useState(false),
    [note, say] = useState(""),
    [editor, edit] = useState<Editor>(),
    [folder, name] = useState(""),
    [filter, search] = useState(""),
    [confirm, ask] = useState(false);
  const prefix = path ? path + "/" : "";
  async function run(fn: () => Promise<void>) {
    wait(true);
    say("");
    try {
      await fn();
    } catch (e) {
      say(String(e));
    } finally {
      wait(false);
    }
  }
  async function list(target: string) {
    const data = await remote(slot, "list", { path: target });
    change(target);
    set(data);
    search("");
    name("");
  }
  useEffect(() => {
    void run(() => list(""));
  }, []);
  async function read(file: Entry) {
    if (file.dir) return list(prefix + file.name);
    if (file.bytes > 1024 * 1024) {
      say("超过 1 MiB，请直接下载。");
      return;
    }
    const data = await remote(slot, "read", { path: prefix + file.name });
    try {
      const bytes = Uint8Array.from(atob(data.data), (c) => c.charCodeAt(0));
      const text = new TextDecoder("utf-8", {
        fatal: true,
        ignoreBOM: true,
      }).decode(bytes);
      if (text.includes("\0")) throw Error();
      edit({ text, source: text, name: file.name, hash: data.hash });
    } catch {
      say("此文件无法按 UTF-8 文本预览，请直接下载。");
    }
  }
  async function save() {
    if (!editor || !editor.name.trim() || editor.name.includes("/"))
      throw Error("请填写单个文件名");
    const bytes = new TextEncoder().encode(editor.text);
    if (bytes.length > 1024 * 1024) throw Error("编辑内容限 1 MiB");
    let encoded = "";
    for (let i = 0; i < bytes.length; i += 8192)
      encoded += String.fromCharCode(...bytes.subarray(i, i + 8192));
    await remote(slot, "write", {
      path: prefix + editor.name,
      hash: editor.hash,
      data: btoa(encoded),
    });
    edit(undefined);
    await list(path);
    say("已保存至对端");
  }
  return (
    <section className="explorer">
      <div className="row wrap">
        <button
          disabled={busy || !path || !!editor}
          title="返回上级"
          onClick={() =>
            run(() => list(path.split("/").slice(0, -1).join("/")))
          }
        >
          <ArrowUp />
        </button>
        <strong className="grow">
          共享目录 / {prefix}
          {editor?.name}
        </strong>
        <small>{result && (result.write ? "可读写" : "只读")}</small>
        {!editor && (
          <button
            title="刷新"
            disabled={busy}
            onClick={() => run(() => list(path))}
          >
            <RefreshCw />
          </button>
        )}
      </div>
      {editor ? (
        <>
          <div className="row wrap">
            {!editor.hash && (
              <input
                aria-label="文件名"
                placeholder="文件名"
                value={editor.name}
                onChange={(e) => edit({ ...editor, name: e.target.value })}
              />
            )}
            <button
              disabled={busy}
              onClick={() => {
                if (!confirm && editor.text !== editor.source) {
                  ask(true);
                  return;
                }
                edit(undefined);
                ask(false);
                say("");
              }}
            >
              {confirm ? "放弃更改" : "返回目录"}
            </button>
            {result?.write && (
              <button
                className="primary"
                disabled={
                  busy ||
                  !editor.name ||
                  (!!editor.hash && editor.text === editor.source)
                }
                onClick={() => run(save)}
              >
                <Save />
                保存到对端
              </button>
            )}
          </div>
          <textarea
            aria-label="远程文本"
            className="editor"
            readOnly={!result?.write || busy}
            spellCheck={false}
            value={editor.text}
            onChange={(e) => {
              ask(false);
              edit({ ...editor, text: e.target.value });
            }}
          />
        </>
      ) : (
        result && (
          <>
            <div className="row wrap">
              <input
                className="grow"
                placeholder="搜索当前目录"
                value={filter}
                onChange={(e) => search(e.target.value)}
              />
              {result.write && (
                <>
                  <button
                    className="soft"
                    disabled={busy}
                    onClick={() => edit({ name: "", source: "", text: "" })}
                  >
                    <Plus />
                    新建文本
                  </button>
                  <button
                    className="soft"
                    disabled={busy}
                    onClick={() =>
                      run(async () => {
                        await remote(slot, "upload", { path: prefix });
                        await list(path);
                      })
                    }
                  >
                    <Upload />
                    上传
                  </button>
                </>
              )}
            </div>
            <div className="entries">
              {result.items
                .filter((f) =>
                  f.name.toLowerCase().includes(filter.toLowerCase()),
                )
                .map((f) => (
                  <div className="row" key={f.name}>
                    <button
                      className="grow"
                      disabled={busy}
                      onClick={() => run(() => read(f))}
                    >
                      {f.dir ? <Folder /> : <FileText />}
                      {f.name}
                    </button>
                    {!f.dir && (
                      <>
                        <small>{Math.ceil(f.bytes / 1024)} KB</small>
                        <button
                          title="下载"
                          disabled={busy}
                          onClick={() =>
                            run(() =>
                              remote(slot, "download", {
                                path: prefix + f.name,
                              }),
                            )
                          }
                        >
                          <Download />
                        </button>
                      </>
                    )}
                  </div>
                ))}
              {!result.items.length && <small>目录为空</small>}
            </div>
            {result.write && (
              <div className="row">
                <input
                  className="grow"
                  placeholder="新文件夹名称"
                  value={folder}
                  onChange={(e) => name(e.target.value)}
                />
                <button
                  disabled={busy || !folder.trim() || folder.includes("/")}
                  onClick={() =>
                    run(async () => {
                      await remote(slot, "mkdir", { path: prefix + folder });
                      await list(path);
                    })
                  }
                >
                  <FolderPlus />
                  创建目录
                </button>
              </div>
            )}
          </>
        )
      )}
      {busy && <small>正在与对端同步…</small>}
      {note && <p role="status">{note}</p>}
    </section>
  );
}
function DeviceCard({ p, s }: { p: Peer; s: Snapshot }) {
  const [code, set] = useState(""),
    [confirm, ask] = useState(false),
    [view, change] = useState(""),
    [initial, setInitial] = useState("user"),
    [write, allow] = useState(false);
  const ready = p.id && online(p) && p.version === "2",
    slot = p.slot;
  const switchView = (v: string) => {
    if (v === "share") {
      setInitial("user");
      allow(false);
    }
    change(v === view ? "" : v);
  };
  return (
    <div className="sheet pad paired">
      <div className="row wrap">
        <span className="avatar">
          <Monitor />
        </span>
        <div className="grow">
          <strong>
            {p.name || "等待连接"} · {slot}
          </strong>
          <small>
            {p.addr}　{p.mode === "host" ? "接收连接" : "主动连接"}
          </small>
        </div>
        <span className="tag">
          {online(p) ? "已连接" : p.last ? "离线" : "未连接"}
        </span>
        {p.mode === "host" && (
          <button
            onClick={() =>
              code
                ? set("")
                : call<string>("code", { slot }).then(set).catch(showError)
            }
          >
            {code ? "隐藏" : "显示"}配对码
          </button>
        )}
        <button
          className="warn"
          onClick={() =>
            confirm
              ? call("link", { mode: "off", value: slot })
                  .then(refresh)
                  .catch(showError)
              : ask(true)
          }
        >
          {confirm ? "确认解除并取消未送达消息" : "解除连接"}
        </button>
        {confirm && <button onClick={() => ask(false)}>取消</button>}
      </div>
      {code && (
        <label>
          仅通过可信渠道交给自己的另一台设备
          <input readOnly value={code} onFocus={(e) => e.target.select()} />
        </label>
      )}
      {p.error && <small className="warn">{p.error}</small>}
      {p.id && (
        <>
          <div className="row wrap controls">
            <button
              className={view === "files" ? "active" : "soft"}
              disabled={!ready && view !== "files"}
              onClick={() => switchView("files")}
            >
              <Folder />
              对端文件
            </button>
            <button
              className={view === "watch" ? "active" : "soft"}
              disabled={!ready && view !== "watch"}
              onClick={() => switchView("watch")}
            >
              <Monitor />
              申请观看
            </button>
            <button onClick={() => switchView("share")}>
              <Share2 />
              {p.share ? "管理本机共享" : "共享本机目录"}
            </button>
            <button
              className={view === "access" ? "active" : ""}
              onClick={() => switchView("access")}
            >
              <ShieldCheck />
              访问权限
            </button>
            {p.share && <small>{p.write ? "可读写" : "只读"}共享中</small>}
          </div>
          {p.version !== "2" && (
            <small>双方都升级至 0.5 后可使用目录与画面分享。</small>
          )}
          {view === "access" && <AccessPanel s={s} slot={slot} />}
          {view === "share" && (
            <div className="sharing">
              {p.share ? (
                <>
                  <p>
                    {displayFolder(p.share)} · {p.write ? "可读写" : "只读"}
                  </p>
                  <button
                    className="warn"
                    onClick={() =>
                      call("unshare", { slot, device: p.id })
                        .then(refresh)
                        .catch(showError)
                    }
                  >
                    停止共享
                  </button>
                </>
              ) : (
                <>
                  <p>
                    只向所选对象开放目录及子目录。可在「访问权限」中放行其他对象。请选择专用目录，避开密钥和隐私文件。
                  </p>
                  <div className="row wrap">
                    <strong>首次开放给</strong>
                    <select
                      aria-label="首次开放给"
                      value={initial}
                      onChange={(e) => setInitial(e.target.value)}
                    >
                      {initial !== "user" &&
                        !s.agents.some(
                          (a) => a.id === slot + "/" + initial,
                        ) && (
                          <option value={initial} disabled>
                            成员已离开，请重新选择
                          </option>
                        )}
                      <option value="user">对端桌面用户</option>
                      {s.agents
                        .filter((a) => a.id.startsWith(slot + "/"))
                        .map((a) => (
                          <option key={a.id} value={a.id.split("/")[1]}>
                            {a.name} · {a.id.split("/")[1]}
                          </option>
                        ))}
                    </select>
                  </div>
                  <div className="row wrap">
                    <button
                      role="switch"
                      aria-checked={write}
                      onClick={() => allow(!write)}
                    >
                      {write ? <Check /> : null}允许新建和修改文件
                    </button>
                    <button
                      className="primary"
                      onClick={() =>
                        invoke("share_folder", {
                          slot,
                          device: p.id,
                          write,
                          actor: initial,
                        })
                          .then(refresh)
                          .catch(showError)
                      }
                    >
                      选择{write ? "读写" : "只读"}目录
                    </button>
                  </div>
                </>
              )}
            </div>
          )}
          {view === "files" && <Files slot={slot} />}
          {view === "watch" && <Viewer slot={slot} exit={() => change("")} />}
        </>
      )}
    </div>
  );
}
export function LinkPanel({ s }: { s: Snapshot }) {
  const [mode, set] = useState("host"),
    [value, input] = useState(""),
    [busy, wait] = useState(false);
  const join = mode === "join";
  return (
    <section className="links">
      {s.peers.map((p) => (
        <DeviceCard key={p.slot + ":" + p.id} p={p} s={s} />
      ))}
      <div className="sheet pad">
        <div className="row wrap">
          <Network />
          <h2 className="grow">添加局域网设备</h2>
          {["host", "join"].map((m, i) => (
            <button
              key={m}
              className={mode === m ? "active" : ""}
              onClick={() => {
                set(m);
                input("");
              }}
            >
              {i ? "加入连接" : "创建连接"}
            </button>
          ))}
        </div>
        <p>
          {join
            ? "粘贴对方生成的完整配对码。使用 Tailscale 时，两台电脑需在虚拟网络中互通。"
            : "填写这台电脑的局域网或 Tailscale IPv4 地址。每台设备使用独立的端口和配对码。"}
          连接后同步设备名、成员和任务状态，文件夹与画面需单独分享。
        </p>
        <div className="row wrap">
          <input
            aria-label={join ? "配对码" : "本机地址"}
            className="grow"
            placeholder={
              join
                ? "粘贴另一台设备的配对码"
                : "本机 IPv4 和端口，例如 192.168.1.20:45820"
            }
            value={value}
            onChange={(e) => input(e.target.value)}
          />
          <button
            className="primary"
            disabled={!value.trim() || busy}
            onClick={async () => {
              try {
                wait(true);
                await call("link", { mode, value });
                input("");
                refresh();
              } catch (e) {
                showError(e);
              } finally {
                wait(false);
              }
            }}
          >
            {join ? "开始连接" : "创建配对码"}
          </button>
        </div>
        <small>配对码包含密钥。创建后在对应设备卡片上点「显示配对码」。</small>
      </div>
    </section>
  );
}
