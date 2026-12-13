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
  eyeSets,
  pupils,
  glyphNames,
} from "./shared";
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
type System = { cli: string; root: string; found: string[]; version: string };
export function Desktop({ s, err }: { s: Snapshot; err: string }) {
  const updates = useUpdates();
  const [page, route] = useState("home"),
    [target, edit] = useState<Target>(),
    [selection, select] = useState("codex"),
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
          <button className="primary" onClick={() => picker(true)}>
            <Send />
            发消息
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
                <div className="sheet">{s.agents.slice(0, 6).map(card)}</div>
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
              s={s}
              a={s.agents.find((a) => a.id === selection)}
              key={selection}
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
              先将程序放到固定目录，再安装
              Skill。安装会记录下方命令行路径。也可以手动另存并配置。
            </p>
            <code>{system?.cli}</code>
            <button onClick={() => save("skill")} className="soft">
              <Download />
              另存 SKILL.md
            </button>
            <Install />
            <h3>在 PowerShell 中体验收发</h3>
            <pre>
              {'& "' +
                system?.cli +
                '" --as codex notify --text "请复核本次改动"\n& "' +
                system?.cli +
                '" --as codex inbox --unread'}
            </pre>
            <p>
              第一条命令以 Codex
              的名义向本机用户发信。从刘海回复后，用第二条命令查收。成员 ID
              用于路由，当前不做身份鉴权。空闲会话不会自动启动。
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
function Install() {
  const [notice, say] = useState("");
  async function add(agent: string) {
    try {
      say(
        "已安装到 " +
          (await call<string>("install", { agent })) +
          "。在原厂应用中新建会话后试用。",
      );
    } catch (e) {
      say(String(e));
    }
  }
  return (
    <>
      <h3>安装到当前用户的技能目录</h3>
      <div className="row wrap">
        {[
          ["codex", "Codex"],
          ["claude", "Claude Code"],
          ["agy", "Antigravity"],
        ].map(([agent, name]) => (
          <button className="soft" key={agent} onClick={() => add(agent)}>
            安装到 {name}
          </button>
        ))}
      </div>
      <p className="help">
        {notice || "不覆盖已有的同名 Skill。系统不会自动更改 PATH。"}
      </p>
    </>
  );
}
function AgentForm({
  s,
  a,
  select,
  system,
}: {
  s: Snapshot;
  a?: Agent;
  select: (id: string) => void;
  system?: System;
}) {
  const [note, set] = useState(""),
    [key, id] = useState(a?.id || "");
  const far = remote(key);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    try {
      await call("agent", Object.fromEntries(new FormData(e.currentTarget)));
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
          <input name="name" required readOnly={far} defaultValue={a?.name} />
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
          <Eyes s={s} id={key} />
        </>
      )}
    </div>
  );
}
function Eyes({ s, id }: { s: Snapshot; id: string }) {
  const key = "eyes-" + id.replace("/", "-"),
    style = s.prefs[key] || [0, 0];
  return (
    <div className="row">
      <label className="grow">
        眼形
        <select
          value={style[0]}
          onChange={(e) => setPref(key, [Number(e.target.value), style[1]])}
        >
          {eyeSets.map((n, i) => (
            <option key={n} value={i}>
              {n}
            </option>
          ))}
        </select>
      </label>
      <label className="grow">
        瞳孔
        <select
          value={style[1]}
          onChange={(e) => setPref(key, [style[0], Number(e.target.value)])}
        >
          {pupils.map((n, i) => (
            <option key={n} value={i}>
              {n}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
}
function Appearance({ s }: { s: Snapshot }) {
  const [screens, set] = useState<string[]>([]),
    [mode, change] = useState("quiet"),
    [member, pick] = useState("codex"),
    [event, type] = useState(0);
  useEffect(() => {
    invoke<string[]>("monitors").then(set).catch(showError);
  }, []);
  const p = s.prefs;
  return (
    <div className="sheet pad">
      <div className="preview">
        <Notch s={s} mode={mode} member={member} event={event} />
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
      <h3>个性化眼睛</h3>
      <div className="row">
        <label className="grow">
          成员
          <select
            value={member}
            onChange={(e) => {
              pick(e.target.value);
              change("watch");
            }}
          >
            {s.agents.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        </label>
        <div className="grow" onFocus={() => change("watch")}>
          <Eyes s={s} id={member} />
        </div>
      </div>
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
