import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowUp,
  Asterisk,
  Bot,
  Download,
  FileText,
  Fish,
  Hexagon,
  ImagePlus,
  Paperclip,
  Triangle,
  X,
} from "lucide-react";

export interface Agent {
  id: string;
  name: string;
  role: string;
  task: string;
  updated: number;
}
export interface Msg {
  kind: number;
  id: string;
  sender: string;
  dest: string;
  time: number;
  text: string;
  state: string;
  parent?: string;
  topic: string;
  source_session?: string;
  target_session?: string;
  seen: boolean;
  files: { name: string; size: number; hash: string }[];
}
export interface Snapshot {
  profiles: Record<string, string>;
  codex: Record<
    string,
    { client: string; thread: string; wake: boolean; status: string | null }
  >;
  name: string;
  device: string;
  agents: Agent[];
  messages: Msg[];
  inbox: Msg[];
  prefs: Record<string, any>;
  peer: string | null;
  peer_id?: string;
  last: number | null;
  link: string | null;
  addr: string | null;
  error: string | null;
  queued: number;
}
export interface Target {
  agent: string;
  message?: Msg;
}
export const events = ["新消息", "待确认", "收到文件", "任务完成", "异常"];
export const eyeSets = ["椭圆", "圆眼", "猫眼", "圆角方眼"],
  pupils = ["椭圆", "圆点", "竖瞳", "星芒"];
export const features = ["敲门", "递东西", "举手", "庆祝", "串门", "观看屏幕"];
export const glyphNames = [
  "信封",
  "举手",
  "文件夹",
  "完成",
  "提醒",
  "铃铛",
  "星光",
  "对话",
];
export const call = <T = void,>(action: string, data: unknown = {}) =>
  invoke<T>("call", { action, data });
export function showError(e: unknown) {
  window.dispatchEvent(new CustomEvent("wp-error", { detail: String(e) }));
}
export async function setPref(key: string, value: unknown) {
  try {
    await call("pref", { key, value });
    refresh();
  } catch (e) {
    showError(e);
  }
}
export function refresh() {
  window.dispatchEvent(new Event("wp-refresh"));
}
export const save = (id: string, index = 0) =>
  invoke("export_file", { id, index }).catch(showError);
export const connected = (s: Snapshot) => s.last && Date.now() - s.last < 8000;
export const running = (a: Agent, s: Snapshot) =>
  !!(
    a.task &&
    Date.now() - a.updated < 3600000 &&
    (!a.id.startsWith("peer/") || connected(s))
  );
export const remote = (id: string) => id.startsWith("peer/");
export const label = (s: Snapshot, id: string) =>
  id === "user"
    ? "我"
    : id === "peer/user"
      ? "对端用户"
      : s.agents.find((a) => a.id === id)?.name || id;
export const device = (s: Snapshot, id: string) =>
  remote(id) ? s.peer || "远程设备" : "本机";
export const time = (t: number) =>
  new Date(t).toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
export const brief = (m: Msg) =>
  m.text || m.files.map((f) => f.name).join("、");
export function useData() {
  const [s, set] = useState<Snapshot>(),
    [err, error] = useState("");
  useEffect(() => {
    let ignore = false,
      busy = false,
      again = false,
      display = 0;
    async function read() {
      if (busy) {
        again = true;
        return;
      }
      busy = true;
      try {
        const next = await call<Snapshot>("snapshot");
        if (!ignore)
          set((prev) =>
            JSON.stringify(prev) === JSON.stringify(next) ? prev : next,
          );
      } catch (e) {
        if (!ignore) error(String(e));
      } finally {
        busy = false;
        if (again && !ignore) {
          again = false;
          read();
        }
      }
    }
    function warn(e: Event) {
      error((e as CustomEvent).detail);
      clearTimeout(display);
      display = window.setTimeout(() => error(""), 4800);
    }
    read();
    const id = setInterval(read, 1350);
    window.addEventListener("wp-refresh", read);
    window.addEventListener("wp-error", warn);
    return () => {
      ignore = true;
      clearTimeout(display);
      clearInterval(id);
      window.removeEventListener("wp-refresh", read);
      window.removeEventListener("wp-error", warn);
    };
  }, []);
  return { s, err };
}
export function Avatar({ id }: { id: string }) {
  const who = id.replace("peer/", "");
  const [Icon, color] =
    who === "codex"
      ? ([Hexagon, "green"] as const)
      : who === "claude"
        ? ([Asterisk, "orange"] as const)
        : who === "agy"
          ? ([Triangle, "blue"] as const)
          : who === "dsh"
            ? ([Fish, "aqua"] as const)
            : ([Bot, "purple"] as const);
  return (
    <span className={"avatar " + color}>
      <Icon />
    </span>
  );
}
export function Files({ m }: { m: Msg }) {
  return (
    <>
      {m.files.map((f, i) => (
        <button className="chip" key={i} onClick={() => save(m.id, i)}>
          <Download />
          {f.name} · {Math.ceil(f.size / 1024)} KB
        </button>
      ))}
    </>
  );
}
export function Compose({
  s,
  target,
  back,
}: {
  s: Snapshot;
  target: Target;
  back: () => void;
}) {
  const m = target.message,
    id = target.agent;
  const [peer] = useState(s.peer_id);
  const key =
    "draft." +
    s.device +
    "." +
    (remote(id) ? peer : "local") +
    "." +
    (m?.id || id);
  const [text, change] = useState(() => localStorage.getItem(key) || "");
  const [paths, attach] = useState<string[]>(() =>
    JSON.parse(localStorage.getItem(key + ".files") || "[]"),
  );
  const [busy, setBusy] = useState(false),
    [note, say] = useState("");
  const input = useRef<HTMLTextAreaElement>(null),
    lock = useRef(false);
  useEffect(() => {
    localStorage.setItem(key, text);
    localStorage.setItem(key + ".files", JSON.stringify(paths));
  }, [text, paths, key]);
  useEffect(() => {
    input.current?.focus();
    const off = listen<{ paths: string[] }>("tauri://drag-drop", (e) => {
      if (!lock.current) add(e.payload.paths);
    });
    return () => {
      off.then((f) => f());
    };
  }, []);
  function add(more: string[]) {
    if (paths.length + more.length > 8) {
      say("单次最多 8 份附件");
      return;
    }
    attach((old) => [...new Set([...old, ...more])]);
  }
  async function paste(e: React.ClipboardEvent) {
    const png = Array.from(e.clipboardData.files).find(
      (f) => f.type === "image/png",
    );
    if (!png) return;
    e.preventDefault();
    if (png.size > 16 * 1024 * 1024) {
      say("截图超过 16 MiB");
      return;
    }
    try {
      add([
        await invoke<string>(
          "paste_png",
          new Uint8Array(await png.arrayBuffer()),
        ),
      ]);
    } catch (e) {
      say(String(e));
    }
  }
  async function pick(images: boolean) {
    try {
      add(await invoke<string[]>("pick", { images }));
      input.current?.focus();
    } catch (e) {
      say(String(e));
    }
  }
  async function send() {
    if (lock.current || (!text.trim() && !paths.length)) return;
    lock.current = true;
    setBusy(true);
    try {
      const sent = await call<Msg>("send", {
        parent: m?.id,
        dest: id,
        text,
        paths,
        expected_peer: remote(id) ? peer : null,
      });
      change("");
      attach([]);
      refresh();
      say(
        sent.state === "queued"
          ? "已排队，等待对端接收"
          : "已存入 " + label(s, id) + " 收件箱",
      );
    } catch (e) {
      say(String(e));
    } finally {
      lock.current = false;
      setBusy(false);
      requestAnimationFrame(() => input.current?.focus());
    }
  }
  return (
    <section className="compose surface">
      <textarea
        ref={input}
        onPaste={paste}
        disabled={busy}
        rows={2}
        value={text}
        onChange={(e) => {
          change(e.target.value);
          say("");
        }}
        placeholder={(m ? "回复 " : "发消息给 ") + label(s, id) + "…"}
        onKeyDown={(e) => {
          if (
            e.key === "Enter" &&
            !e.shiftKey &&
            !e.nativeEvent.isComposing &&
            e.keyCode !== 229
          ) {
            e.preventDefault();
            send();
          }
        }}
      />
      {paths.length > 0 && (
        <div className="row wrap files">
          {paths.map((p) => (
            <button
              key={p}
              className="chip"
              title={p}
              onClick={() => attach(paths.filter((x) => x !== p))}
            >
              <FileText />
              {p.split(/[\\/]/).pop()?.slice(0, 20)}
              <X />
            </button>
          ))}
        </div>
      )}
      <div className="row">
        <button title="选择图片" disabled={busy} onClick={() => pick(true)}>
          <ImagePlus />
        </button>
        <button title="附加文件" disabled={busy} onClick={() => pick(false)}>
          <Paperclip />
        </button>
        <div className="grow" />
        <button disabled={busy} onClick={back}>
          {m ? "退出回复" : "退出编辑"}
        </button>
        <button
          className="primary"
          disabled={busy || (!text.trim() && !paths.length)}
          onClick={send}
        >
          发送
          <ArrowUp />
        </button>
      </div>
      {note && (
        <p className="note" role="status">
          {note}
        </p>
      )}
    </section>
  );
}
