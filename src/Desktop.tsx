import { useState, useEffect, FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  ArrowUpRight,
  Bell,
  Bot,
  Check,
  ChevronRight,
  CircleCheck,
  Download,
  Folder,
  Hand,
  History,
  Inbox,
  Laptop,
  Mail,
  MessageCircle,
  MonitorSmartphone,
  Network,
  Palette,
  Paperclip,
  Plus,
  Radio,
  Reply,
  RefreshCw,
  Save,
  Send,
  Sparkles,
  SquareTerminal,
  TriangleAlert,
  X,
} from "lucide-react";
import {
  Snapshot,
  Agent,
  Msg,
  Target,
  call,
  setPref,
  save,
  refresh,
  showError,
  Avatar,
  Files,
  Compose,
  brief,
  device,
  time,
  label,
  running,
  remote,
  connected,
  events,
  features,
  glyphNames,
} from "./shared";
import { Eyes, useLook } from "./Eyes";
import { Notch } from "./Notch";
import { Updates, useUpdates } from "./Updates";
import logo from "../icon.svg";
const pages = [
  ["home", "工作台", Activity],
  ["inbox", "我的收件箱", Inbox],
  ["history", "协作记录", History],
  ["agents", "成员与互动", Bot],
  ["link", "设备连接", Network],
  ["appearance", "外观与停靠", Palette],
  ["cli", "接入指南", SquareTerminal],
  ["update", "版本更新", RefreshCw],
] as const;
type System = {
  cli: string;
  root: string;
  found: string[];
  version: string;
  short: boolean;
};
import {
  useClients,
  ClientPicker,
  ClientGuide,
  Receiver,
  clientOf,
} from "./Clients";
export function Desktop({ s, err }: { s: Snapshot; err: string }) {
  const updates = useUpdates();
  const clients = useClients();
  const [page, route] = useState("home"),
    [target, edit] = useState<Target>(),
    [selection, select] = useState(s.agents[0]?.id || ""),
    [system, sys] = useState<System>(),
    [pick, picker] = useState(false);
  useEffect(() => {
    const off = listen<string>("navigate", (e) => {
      if (e.payload === "update") void updates.check();
      route(e.payload);
      edit(undefined);
      picker(false);
    });
    call<System>("system").then(sys).catch(showError);
    return () => {
      off.then((f) => f());
    };
  }, []);
  const unread = s.inbox.filter((m) => !m.seen).length;
  const canSend = s.agents.length > 0 || !!s.peer;
  const newMember = () => {
    select("");
    route("agents");
  };
  const command = system?.short
    ? "dwp"
    : "& '" + (system?.cli || "dwp.exe").replaceAll("'", "''") + "'";
  const busy = s.agents.filter((a) => running(a, s));
  function open(t: Target) {
    picker(false);
    edit(t);
    if (t.message)
      call("read", { id: t.message.id }).then(refresh).catch(showError);
  }
  function close() {
    edit(undefined);
    picker(false);
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.isComposing) close();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  function card(a: Agent) {
    return (
      <button
        className="member"
        key={a.id}
        onClick={() => open({ agent: a.id })}
      >
        <Avatar id={a.id} />
        <span className="grow">
          <strong>{a.name}</strong>
          <small>{running(a, s) ? a.task : a.role || "独立收件箱"}</small>
        </span>
        <small>{device(s, a.id)}</small>
        <ChevronRight />
      </button>
    );
  }
  const inbox = (messages: Msg[], history = false) => (
    <div className="sheet mail">
      {!messages.length && (
        <div className="empty">
          <Mail />
          <strong>{history ? "还没有协作记录" : "暂时没有新消息"}</strong>
          <small>接入 Agent 后，发送给你的消息会显示在这里。</small>
          <button onClick={() => route("cli")}>
            查看接入指南 <ArrowUpRight />
          </button>
        </div>
      )}
      {messages.map((m) => (
        <article key={m.id}>
          <div className="row">
            <Avatar id={m.sender} />
            <span className="grow">
              <strong>{label(s, m.sender)}</strong>{" "}
              <small>
                {device(s, m.sender)}{" "}
                {history
                  ? " → " + label(s, m.dest) + " · " + device(s, m.dest)
                  : ""}
              </small>
            </span>
            {!m.seen && m.dest === "user" && <span className="dot" />}
            <small>{time(m.time)}</small>
          </div>
          <p>{m.text}</p>
          <div className="row wrap">
            <Files m={m} />
          </div>
          <div className="row">
            <small className="grow">
              {m.state === "queued"
                ? "等待同步"
                : m.state === "delivered"
                  ? "对端已接收"
                  : m.state === "cancelled"
                    ? "已撤销"
                    : m.seen
                      ? "本机已读"
                      : "已存入收件箱"}{" "}
              {m.parent ? " · 回复" : ""}
            </small>
            {m.dest === "user" && (
              <>
                {!m.seen && (
                  <button
                    onClick={() =>
                      call("read", { id: m.id }).then(refresh).catch(showError)
                    }
                  >
                    <Check />
                    标为已读
                  </button>
                )}
                <button
                  className="soft"
                  onClick={() => open({ agent: m.sender, message: m })}
                >
                  <Reply />
                  回复
                </button>
              </>
            )}
          </div>
        </article>
      ))}
    </div>
  );
  return (
    <div className="desktop">
      <aside>
        <div className="logo">
          <img src={logo} />
          WorkPartner
        </div>
        {pages.map(([key, name, Icon], i) => (
          <button
            key={key}
            className={page === key ? "active" : ""}
            style={{ marginTop: i === 3 ? 30 : 0 }}
            onClick={() => route(key)}
          >
            <Icon />
            {name}
            <span className="grow" />
            {key === "inbox" && !!unread && <b>{unread}</b>}
            {key === "update" &&
              (updates.release?.available ? (
                <b className="new-ver">新版</b>
              ) : (
                <small>v{system?.version}</small>
              ))}
          </button>
        ))}
        <div className="grow" />
        <div className="row device">
          <Laptop />
          <span className="grow">
            <strong>{s.name}</strong>
            <small>本地节点运行中</small>
          </span>
          <span className="dot" />
        </div>
      </aside>
      <main>
        <header className="row">
          <div className="grow">
            <small>WorkPartner　/　{s.name}</small>
            <h1>{pages.find((p) => p[0] === page)?.[1]}</h1>
          </div>
          <button
            className="primary"
            onClick={() => (canSend ? picker(true) : newMember())}
          >
            {canSend ? (
              <>
                <Send />
                发消息
              </>
            ) : (
              <>
                <Plus />
                添加成员
              </>
            )}
          </button>
        </header>
        {page === "home" && (
          <>
            <section className="banner">
              <div className="row">
                <span className="tag">
                  <Radio />
                  本机已就绪
                </span>
                {!!connected(s) && <span className="tag">已连接 {s.peer}</span>}
              </div>
              <h2>
                {busy.length ? busy.length + " 项工作进行中" : "工作台已就绪"}
              </h2>
              <p>
                {s.agents.length} 个成员收件箱　·　{unread} 条未读　·　
                {s.queued} 条待同步
              </p>
              <button onClick={() => route(s.link ? "agents" : "link")}>
                {s.link ? "查看协作成员" : "连接另一台电脑"} <ArrowUpRight />
              </button>
              <div className="orbit">
                <div />
                <div />
                <div />
                <img src={logo} />
                <span />
                <span />
              </div>
            </section>
            <div className="columns">
              <div>
                <h3>
                  协作成员{" "}
                  <button onClick={() => route("agents")}>
                    管理 <ChevronRight />
                  </button>
                </h3>
                <div className="sheet">
                  {s.agents.length ? (
                    s.agents.slice(0, 6).map(card)
                  ) : (
                    <div className="empty">
                      <Bot />
                      <strong>还没有协作成员</strong>
                      <small>添加一个 Agent，为它创建收件箱。</small>
                      <button onClick={newMember}>
                        <Plus />
                        添加本机成员
                      </button>
                    </div>
                  )}
                </div>
                <button className="manual" onClick={() => route("cli")}>
                  <SquareTerminal />用 Skill 接入原厂 Agent <ArrowUpRight />
                </button>
              </div>
              <div>
                <h3>
                  最近消息
                  <button onClick={() => route("inbox")}>
                    查看全部 <ChevronRight />
                  </button>
                </h3>
                {inbox(s.inbox.slice(0, 3))}
              </div>
            </div>
          </>
        )}
        {page === "inbox" && inbox(s.inbox)}
        {page === "history" && (
          <>
            <p className="help">
              最近 150 条协作消息，包含 Agent 之间的委托。收件回执只代表已入箱。
            </p>
            {inbox(s.messages, true)}
          </>
        )}
        {page === "agents" && (
          <div className="columns profiles">
            <div className="sheet">
              {s.agents.map((a) => (
                <button
                  className={"member " + (selection === a.id ? "active" : "")}
                  key={a.id}
                  onClick={() => select(a.id)}
                >
                  <Avatar id={a.id} />
                  <span className="grow">
                    <strong>{a.name}</strong>
                    <small>
                      {a.id} · {device(s, a.id)}
                    </small>
                  </span>
                </button>
              ))}
              <button onClick={() => select("")}>
                <Plus />
                添加本机成员
              </button>
            </div>
            <AgentForm
              clients={clients}
              s={s}
              a={s.agents.find((a) => a.id === selection)}
              key={selection + "-" + s.agents.some((a) => a.id === selection)}
              select={select}
              system={system}
            />
          </div>
        )}
        {page === "link" && <LinkPanel s={s} />}
        {page === "update" && <Updates u={updates} current={system?.version} />}
        {page === "appearance" && <Appearance s={s} />}
        {page === "cli" && (
          <section className="sheet pad guide">
            <h2>从原厂会话联系同伴</h2>
            <p>
              先在「成员与互动」添加成员，再安装对应的
              Skill。启用短命令后，Agent 可直接使用
              dwp，安装目录包含空格或中文也不影响调用。
            </p>
            <Shortcut
              system={system}
              reload={() => call<System>("system").then(sys)}
            />
            <button onClick={() => save("skill")} className="soft">
              <Download />
              另存 SKILL.md
            </button>
            <ClientGuide s={s} all={clients} add={newMember} />
            <h3>在 PowerShell 中体验收发</h3>
            <pre>
              {command +
                ' --as codex notify --text "请复核本次改动"\n' +
                command +
                " --as codex inbox --unread"}
            </pre>
            <p>
              请先添加 ID 为 codex 的成员。第一条命令以 Codex
              的名义向本机用户发信。从刘海回复后，用第二条命令查收。成员 ID
              用于路由，当前不做身份鉴权。未配置投递的会话需主动查收。
            </p>
            <h3>检测到的命令</h3>
            <p>
              {system?.found.join("、") || "暂无"}
              。检测结果只反映系统路径中的命令，不代表已登录或已连接。
            </p>
            <h3>数据位置</h3>
            <code>{system?.root}</code>
          </section>
        )}
      </main>
      {(target || pick) && (
        <div
          className="scrim"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) close();
          }}
        >
          <div className="dialog">
            <div className="sheet pad">
              <div className="row">
                <strong className="grow">
                  {target
                    ? label(s, target.agent) + " · " + device(s, target.agent)
                    : "选择收件人"}
                </strong>
                <button onClick={close}>
                  <X />
                </button>
              </div>
              {pick && (
                <div className="scroll">
                  {s.agents.map(card)}
                  {s.peer && (
                    <button onClick={() => open({ agent: "peer/user" })}>
                      发给对端用户 · {s.peer}
                    </button>
                  )}
                </div>
              )}
              {target && (
                <p>
                  {target.message ? brief(target.message) : "发送到成员收件箱"}
                </p>
              )}
            </div>
            {target && (
              <Compose
                key={target.message?.id || target.agent}
                s={s}
                target={target}
                back={close}
              />
            )}
          </div>
        </div>
      )}
      {err && <div className="toast">{err}</div>}
    </div>
  );
}
function Shortcut({
  system,
  reload,
}: {
  system?: System;
  reload: () => Promise<void>;
}) {
  const [busy, setBusy] = useState(false),
    [note, notice] = useState("");
  async function toggle() {
    setBusy(true);
    try {
      await call("shortcut", { enable: !system?.short });
      await reload();
      notice("设置已保存。请重启终端和 Agent 客户端后使用。");
    } catch (e) {
      notice(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <code>{system?.cli}</code>
      <div className="row wrap">
        <button
          className={system?.short ? "soft" : "primary"}
          disabled={!system || busy}
          onClick={toggle}
        >
          <SquareTerminal />
          {system?.short ? "停用 dwp 短命令" : "启用 dwp 短命令"}
        </button>
        <small>
          {system?.short ? "已启用 · dwp find" : "仅修改当前用户的 PATH"}
        </small>
      </div>
      <p className="help">
        {note ||
          (system?.short
            ? "如移动程序，请在新位置重新启用。停用时只移除 PATH 入口。"
            : "启用后会在用户目录的 .workpartner\\bin 创建命令入口。重启终端和 Agent 客户端后生效。")}
      </p>
    </>
  );
}
function AgentForm({
  clients,
  s,
  a,
  select,
  system,
}: {
  s: Snapshot;
  a?: Agent;
  select: (id: string) => void;
  system?: System;
  clients: ReturnType<typeof useClients>;
}) {
  const [note, set] = useState(""),
    [key, id] = useState(a?.id || ""),
    [name, rename] = useState(a?.name || "");
  const [client, pickClient] = useState("");
  const far = remote(key);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    try {
      if (!a && s.agents.some((x) => x.id === key))
        throw Error("该成员 ID 已存在，请从左侧选择。");
      await call("agent", {
        ...Object.fromEntries(new FormData(e.currentTarget)),
        ...(a ? {} : { client }),
      });
      set("已保存");
      refresh();
      select(key);
    } catch (e) {
      showError(e);
    }
  }
  const toggles: boolean[] = s.prefs["features-" + key] || [
    true,
    true,
    true,
    true,
    false,
    false,
  ];
  return (
    <div className="sheet pad">
      <form onSubmit={submit}>
        <h2>{a?.name || "新成员"}</h2>
        <p className="help">
          {a
            ? running(a, s)
              ? a.task
              : "暂无任务上报"
            : "为独立实例创建专属收件箱。"}
          {system?.found.includes(key) ? " · 已检测到 CLI" : ""}
        </p>
        {!a && (
          <ClientPicker
            all={clients}
            s={s}
            selected={client}
            choose={(c) => {
              pickClient(c?.id || "");
              let candidate = c?.member || "",
                n = 2;
              while (c && s.agents.some((x) => x.id === candidate)) {
                candidate = c.member + "-" + n++;
              }
              id(candidate);
              rename(c?.name || "");
            }}
          />
        )}
        <label>
          成员 ID
          <input
            name="id"
            value={key}
            readOnly={!!a}
            required
            onChange={(e) => id(e.target.value)}
            placeholder="例如 studio-ui"
          />
        </label>
        <label>
          显示名称
          <input
            name="name"
            required
            readOnly={far}
            value={name}
            onChange={(e) => rename(e.target.value)}
          />
        </label>
        <label>
          角色与特长
          <input name="role" readOnly={far} defaultValue={a?.role} />
        </label>
        {!far && (
          <div className="row">
            <button className="primary">
              <Save />
              保存成员
            </button>
            <small>{note}</small>
          </div>
        )}
      </form>
      {a && !far && (
        <>
          <Receiver all={clients} s={s} member={key} cli={system?.cli} />
          {clientOf(s, key, clients) === "codex" && (
            <CodexBinding s={s} id={key} key={key} />
          )}
          <h3>桌面互动偏好</h3>
          <div className="switches">
            {features.map((v, i) => (
              <button
                role="switch"
                aria-checked={toggles[i]}
                key={v}
                onClick={() =>
                  setPref(
                    "features-" + key,
                    toggles.map((x, j) => (i === j ? !x : x)),
                  )
                }
              >
                {v}
                <i />
              </button>
            ))}
          </div>
          <small>偏好已保存在本机。互动执行与真实屏幕查看尚未接入。</small>
        </>
      )}
      {a && (
        <>
          <h3>眼睛样式</h3>
          <MemberEyes s={s} id={key} />
        </>
      )}
    </div>
  );
}
function CodexBinding({ s, id }: { s: Snapshot; id: string }) {
  const [rows, setRows] =
      useState<{ id: string; title: string; cwd: string }[]>(),
    [pending, busy] = useState(false),
    [term, search] = useState(""),
    [thread, select] = useState(""),
    [error, report] = useState("");
  const current = Object.hasOwn(s.codex, id) ? s.codex[id] : null;
  const status: Record<string, string> = {
    pending: "等待入队",
    sending: "正在投递",
    queued: "已入原生队列，执行状态未知",
    wake_requested: "已入队并请求唤醒，执行状态未知",
    wake_failed: "已入队，唤醒失败，请手动打开原会话",
    read: "已读，跳过提醒",
    unknown:
      "未确认入队，请检查 Codex 和成员收件箱。为避免重复，系统不会自动重试。",
  };
  async function run(fn: () => Promise<void>) {
    busy(true);
    report("");
    try {
      await fn();
    } catch (e) {
      report(String(e));
    } finally {
      busy(false);
    }
  }
  function list() {
    void run(async () => {
      select("");
      setRows(await invoke("codex_threads", { search: term }));
    });
  }
  function bind(thread: string) {
    void run(async () => {
      await call("codex_bind", { agent: id, thread });
      setRows(undefined);
      select("");
      refresh();
    });
  }
  return (
    <details className="codex-binding" open={!!current || undefined}>
      <summary>Codex 原生队列 · {current ? "已绑定" : "实验功能"}</summary>
      {current ? (
        <>
          <p>会话 {current.thread}</p>
          <label className="row wake-switch">
            <input
              type="checkbox"
              disabled={pending}
              checked={current.wake}
              onChange={(e) => {
                const enabled = e.target.checked;
                void run(async () => {
                  await call("codex_wake", {
                    agent: id,
                    thread: current.thread,
                    enabled,
                  });
                  refresh();
                });
              }}
            />
            入队后尝试唤醒未加载的会话
          </label>
          <small>
            可能打开 Codex 窗口并消耗额度。隔离环境与自定义 CODEX_HOME
            不唤醒。解绑后自动关闭。
          </small>
          <small>
            最近一次投递 ·{" "}
            {current.status ? status[current.status] : "暂无提醒"}
          </small>
          <p>
            <button disabled={pending} onClick={() => bind("")}>
              解除绑定
            </button>
          </p>
          <small>解绑会取消待发提醒，无法撤回已开始投递的内容。</small>
        </>
      ) : (
        <>
          <p>
            绑定后，本机和配对设备发给此成员的新消息会触发 Codex
            查收提醒，可能消耗模型额度。回复只进收件箱。请选定可信设备和会话。
          </p>
          <div className="row wrap">
            <input
              aria-label="搜索 Codex 会话"
              className="grow"
              placeholder="会话名称或完整 ID（可选）"
              value={term}
              onChange={(e) => search(e.target.value)}
            />
            <button className="soft" disabled={pending} onClick={list}>
              {pending ? "处理中…" : "读取本机会话"}
            </button>
          </div>
          {rows &&
            (rows.length ? (
              <>
                <label>
                  最近的本机会话
                  <select
                    aria-label="Codex 会话"
                    value={thread}
                    onChange={(e) => select(e.target.value)}
                  >
                    <option value="">请选择会话</option>
                    {rows.map((r) => (
                      <option value={r.id} key={r.id}>
                        {r.title} · {r.id.slice(-10)} · {r.cwd}
                      </option>
                    ))}
                  </select>
                </label>
                <small>{thread}</small>
                <div>
                  <button
                    className="primary"
                    disabled={!thread || pending}
                    onClick={() => bind(thread)}
                  >
                    绑定并启用
                  </button>
                </div>
              </>
            ) : (
              <small>没有找到会话，请调整关键词或检查 Codex 版本。</small>
            ))}
        </>
      )}
      {error && <p role="alert">{error}</p>}
      <p className="help">
        只向队列写入查收命令。会话空闲或关闭时，可能需要手动打开原应用才能处理。
      </p>
    </details>
  );
}
function MemberEyes({ s, id }: { s: Snapshot; id: string }) {
  const state = useLook(s, id);
  return <Eyes key={state.key} state={state} s={s} />;
}
function Appearance({ s }: { s: Snapshot }) {
  const [screens, set] = useState<string[]>([]),
    [mode, change] = useState("quiet"),
    [selected, pick] = useState(""),
    [event, type] = useState(0);
  useEffect(() => {
    invoke<string[]>("monitors").then(set).catch(showError);
  }, []);
  const p = s.prefs;
  const member = s.agents.some((a) => a.id === selected) ? selected : "";
  const eyes = useLook(s, member);
  return (
    <div className="sheet pad">
      <div className="preview">
        <Notch s={s} mode={mode} look={eyes.look} event={event} />
        <small>形态预览 · 不读取屏幕</small>
        <div className="row">
          {["常态", "观看", "提醒"].map((v, i) => (
            <button
              key={v}
              className={
                mode === ["quiet", "watch", "alert"][i] ? "active" : ""
              }
              onClick={() => change(["quiet", "watch", "alert"][i])}
            >
              {v}
            </button>
          ))}
        </div>
      </div>
      <div className="row">
        <label className="grow">
          显示器
          <select
            value={p.monitor || 0}
            onChange={(e) => setPref("monitor", Number(e.target.value))}
          >
            {screens.map((v, i) => (
              <option value={i} key={i}>
                {v}
              </option>
            ))}
          </select>
        </label>
        <label className="grow">
          停靠位置
          <select
            value={p.edge || "t"}
            onChange={(e) => setPref("edge", e.target.value)}
          >
            <option value="t">顶部居中</option>
            <option value="l">左侧居中</option>
            <option value="r">右侧居中</option>
          </select>
        </label>
      </div>
      <div className="row">
        <label className="grow">
          主题色
          <input
            type="color"
            value={p.accent || "#14654d"}
            onChange={(e) => setPref("accent", e.target.value)}
          />
        </label>
        <label className="grow">
          刘海色
          <input
            type="color"
            value={p.cut || "#101715"}
            onChange={(e) => setPref("cut", e.target.value)}
          />
        </label>
        <label className="grow">
          界面
          <select
            value={p.skin || "system"}
            onChange={(e) => setPref("skin", e.target.value)}
          >
            <option value="system">跟随系统</option>
            <option value="light">浅色</option>
            <option value="dark">深色</option>
          </select>
        </label>
      </div>
      <h3>
        内描边{" "}
        <button
          onClick={() => {
            void setPref("rimSize", 1);
            void setPref("rimOpacity", 38);
            void setPref("rimColor", "");
            void setPref("cutRimColor", "");
          }}
        >
          恢复默认
        </button>
      </h3>
      <div className="rim-settings">
        <label>
          粗细
          <select
            value={p.rimSize ?? 1}
            onChange={(e) => setPref("rimSize", +e.target.value)}
          >
            {[0, 1, 1.5, 2, 3].map((n) => (
              <option key={n} value={n}>
                {n ? n + " px" : "关闭"}
              </option>
            ))}
          </select>
        </label>
        <label>
          不透明度
          <select
            value={p.rimOpacity ?? 38}
            onChange={(e) => setPref("rimOpacity", +e.target.value)}
          >
            {[20, 38, 55, 75, 100].map((n) => (
              <option key={n} value={n}>
                {n}%
              </option>
            ))}
          </select>
        </label>
        {(
          [
            ["rimColor", "界面描边", "#264a3f"],
            ["cutRimColor", "刘海描边", "#e0ede8"],
          ] as const
        ).map(([key, title, fallback]) => (
          <div key={key}>
            <small>{title}</small>
            <div className="tint">
              <input
                aria-label={title}
                type="color"
                value={p[key] || fallback}
                onChange={(e) => setPref(key, e.target.value)}
              />
              <button disabled={!p[key]} onClick={() => setPref(key, "")}>
                {p[key] ? "重置" : "自动"}
              </button>
            </div>
          </div>
        ))}
      </div>
      <h3>个性化眼睛</h3>
      <label>
        应用到
        <select
          aria-label="眼睛样式成员"
          value={member}
          onChange={(e) => {
            pick(e.target.value);
            change("watch");
          }}
        >
          <option value="">默认样式</option>
          {s.agents.map((a) => (
            <option key={a.id} value={a.id}>
              {a.name} · {a.id}
            </option>
          ))}
        </select>
      </label>
      <Eyes key={eyes.key} s={s} state={eyes} watch={() => change("watch")} />
      <h3>提醒图标</h3>
      <div className="row wrap">
        <select
          value={event}
          onChange={(e) => {
            type(+e.target.value);
            change("alert");
          }}
        >
          {events.map((n, i) => (
            <option key={n} value={i}>
              {n}
            </option>
          ))}
        </select>
        {[
          Mail,
          Hand,
          Folder,
          CircleCheck,
          TriangleAlert,
          Bell,
          Sparkles,
          MessageCircle,
        ].map((Icon, i) => (
          <button
            key={i}
            className={(p["glyph" + event] ?? event) === i ? "active" : ""}
            title={glyphNames[i]}
            onClick={() => {
              setPref("glyph" + event, i);
              change("alert");
            }}
          >
            <Icon />
          </button>
        ))}
      </div>
    </div>
  );
}
function LinkPanel({ s }: { s: Snapshot }) {
  const [value, input] = useState(""),
    [code, set] = useState(""),
    [joining, toggle] = useState(false),
    [confirm, ask] = useState(false);
  async function act(mode: string) {
    try {
      const res = await call<string>("link", { mode, value });
      set(mode === "host" ? res : "");
      input("");
      ask(false);
      refresh();
    } catch (e) {
      showError(e);
    }
  }
  return (
    <div className="sheet pad guide">
      <div className="row">
        <MonitorSmartphone />
        <h2>
          {connected(s)
            ? s.peer + " · 已连接"
            : s.link
              ? "等待对端连接"
              : "连接另一台电脑"}
        </h2>
      </div>
      <p>
        首版支持一对一局域网连接。两台电脑都运行 WorkPartner
        后，在一端创建连接，在另一端加入。
      </p>
      {s.link ? (
        <>
          <code>
            {s.addr} · {s.link === "host" ? "接收连接" : "主动连接"}
          </code>
          <p>
            待同步 {s.queued} 条　{s.last ? "最近在线 " + time(s.last) : ""}
          </p>
          {s.error && <p className="warn">{s.error}</p>}
          {s.link === "host" && (
            <button
              className="soft"
              onClick={() =>
                code ? set("") : call<string>("code").then(set).catch(showError)
              }
            >
              {code ? "隐藏配对码" : "显示配对码"}
            </button>
          )}
          {code && (
            <>
              <label>
                请仅通过可信渠道交给自己的另一台设备
                <input
                  value={code}
                  readOnly
                  onFocus={(e) => e.target.select()}
                />
              </label>
              <small>配对码包含连接密钥，解除后失效。</small>
            </>
          )}
          <hr />
          <button
            className="warn"
            onClick={() => (confirm ? act("off") : ask(true))}
          >
            {confirm ? "确认解除并取消未送达消息" : "解除连接"}
          </button>
          {confirm && <button onClick={() => ask(false)}>取消</button>}
        </>
      ) : (
        <>
          <div className="row">
            <button
              className={!joining ? "active" : ""}
              onClick={() => {
                toggle(false);
                input("");
              }}
            >
              创建连接
            </button>
            <button
              className={joining ? "active" : ""}
              onClick={() => {
                toggle(true);
                input("");
              }}
            >
              加入连接
            </button>
          </div>
          <label>
            {joining ? "另一台电脑生成的配对码" : "本机局域网 IPv4 地址及端口"}
            <input
              value={value}
              onChange={(e) => input(e.target.value)}
              placeholder={joining ? "粘贴配对码" : "例如 192.168.1.20:45820"}
            />
          </label>
          <button
            className="primary"
            disabled={!value.trim()}
            onClick={() => act(joining ? "join" : "host")}
          >
            <Network />
            {joining ? "开始连接" : "创建配对码"}
          </button>
        </>
      )}
      <p className="help">
        连接后双方交换设备名、成员名录及任务状态。消息与附件仅同步明确发给对端的内容。每条消息最多
        8 个附件，合计 16 MiB。
      </p>
    </div>
  );
}
