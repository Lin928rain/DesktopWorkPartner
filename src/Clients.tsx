import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  device,
  activities,
  call,
  refresh,
  Snapshot,
  showError,
  Avatar,
} from "./shared";
import { Check, ChevronRight, Download, RefreshCw, Search } from "lucide-react";
import "./clients.css";

type Client = {
  id: string;
  name: string;
  member: string;
  route: "plugin" | "observer" | "hook" | "inbox" | "codex";
  skill: string | null;
  detected: boolean;
  history: boolean;
  auto: boolean;
  program?: string;
};
type Session = {
  id: string;
  title: string;
  cwd?: string;
  state?: string;
  live?: boolean;
};
function request<T>(action: string, client = "") {
  return invoke<T>("adapter", { client, action });
}
const routeNames = {
  plugin: "原生插件",
  observer: "会话插件",
  hook: "回合结束回调",
  inbox: "主动查收",
  codex: "原生队列",
};
export function useClients() {
  const [all, set] = useState<Client[]>([]);
  useEffect(() => {
    request<Client[]>("catalog").then(set).catch(showError);
  }, []);
  return all;
}
export function ClientPicker({
  all,
  selected,
  choose,
  s,
}: {
  all: Client[];
  selected: string;
  choose: (c?: Client) => void;
  s: Snapshot;
}) {
  const [query, find] = useState(""),
    [page, flip] = useState(0);
  const matches = all
    .filter((c) =>
      [c.name, c.id, c.member, c.program || ""]
        .join(" ")
        .toLowerCase()
        .includes(query.trim().toLowerCase()),
    )
    .sort((a, b) => Number(b.detected) - Number(a.detected));
  const shown = matches.slice(page * 6, page * 6 + 6);
  return (
    <div className="client-picker">
      <div className="row wrap">
        <div className="client-search grow">
          <Search />
          <input
            aria-label="搜索客户端"
            placeholder={"搜索 " + all.length + " 个客户端"}
            value={query}
            onChange={(e) => {
              find(e.target.value);
              flip(0);
            }}
          />
        </div>
        <button type="button" aria-pressed={!selected} onClick={() => choose()}>
          通用 CLI
        </button>
      </div>
      <div className="presets client-grid">
        {shown.map((c) => (
          <button
            type="button"
            className={c.id === selected ? "active" : ""}
            aria-pressed={c.id === selected}
            key={c.id}
            onClick={() => choose(c)}
          >
            <Avatar id={c.id} />
            <span>
              <strong>{c.name}</strong>
              <small>
                {c.detected ? "已检测 · " : ""}
                {routeNames[c.route]}
                {s.agents.some((a) => a.id === c.member) ? " · 已添加" : ""}
              </small>
            </span>
          </button>
        ))}
      </div>
      <div className="row">
        <small className="grow">
          {all.find((c) => c.id === selected)?.name || "自定义成员"} ·{" "}
          {matches.length ? matches.length + " 个结果" : "无匹配项"}
        </small>
        {matches.length > 6 && (
          <>
            <button
              type="button"
              disabled={!page}
              onClick={() => flip(page - 1)}
            >
              上一页
            </button>
            <small>
              {page + 1} / {Math.ceil(matches.length / 6)}
            </small>
            <button
              type="button"
              disabled={(page + 1) * 6 >= matches.length}
              onClick={() => flip(page + 1)}
            >
              下一页
            </button>
          </>
        )}
      </div>
    </div>
  );
}
export function clientOf(s: Snapshot, member: string, all: Client[]) {
  const bound = Object.hasOwn(s.codex, member) ? s.codex[member] : undefined;
  if (bound) return bound.client;
  if (Object.hasOwn(s.profiles, member)) return s.profiles[member];
  return all.find((c) => c.member === member || c.id === member)?.id || "";
}
export function SkillTools({ c, member }: { c: Client; member: string }) {
  const [note, say] = useState("");
  async function skill(save: boolean) {
    try {
      const path = await call<string>("client_skill", {
        client: c.id,
        agent: member,
        export: save,
      });
      say(
        (save
          ? "已导出，可在客户端手动导入 · "
          : "已安装，重启客户端后生效 · ") + path,
      );
    } catch (e) {
      say(String(e));
    }
  }
  return (
    <>
      <div className="row wrap">
        {c.skill && (
          <button className="soft" onClick={() => skill(false)}>
            <Download />
            安装或升级 Skill
          </button>
        )}
        <button onClick={() => skill(true)}>导出专属 Skill</button>
      </div>
      <small className="client-note">
        {note ||
          (c.skill
            ? "安装到当前用户的技能目录，保留已修改的文件。"
            : "可将导出的说明加入客户端规则，需允许 Agent 执行本机命令。")}
      </small>
    </>
  );
}
export function ClientGuide({
  all,
  s,
  add,
}: {
  all: Client[];
  s: Snapshot;
  add: () => void;
}) {
  const members = s.agents.filter((a) => !a.id.includes("/"));
  const [id, set] = useState("");
  const member = members.find((a) => a.id === id) || members[0];
  const c = member && all.find((c) => c.id === clientOf(s, member.id, all));
  return (
    <>
      <h3>按成员接入</h3>
      <div className="row">
        {member && (
          <select
            aria-label="配置成员"
            className="grow"
            value={member.id}
            onChange={(e) => set(e.target.value)}
          >
            {members.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} · {a.id}
              </option>
            ))}
          </select>
        )}
        <button className="soft" onClick={add}>
          添加成员
          <ChevronRight />
        </button>
      </div>
      {c && member ? (
        <SkillTools c={c} member={member.id} key={member.id} />
      ) : (
        <small>在「成员与互动」选择客户端后，可为当前身份生成 Skill。</small>
      )}
      <h3>
        本机检测 · {all.filter((c) => c.detected).length} / {all.length}
      </h3>
      <p>
        根据应用、命令和本地目录判断。检测到不代表已登录，也不会自动创建成员。
      </p>
      <div className="client-list">
        {all.map((c) => (
          <div key={c.id}>
            <Avatar id={c.id} />
            <span className="grow">
              <strong>
                {c.detected && <Check />}
                {c.name}
              </strong>
              <small>
                {c.skill ? "Skill · " : ""}
                {c.history ? "会话 · " : ""}
                {routeNames[c.route]}
                {c.route === "hook" && !c.auto ? "（手动）" : ""}
              </small>
            </span>
          </div>
        ))}
      </div>
    </>
  );
}
export function Receiver({
  all,
  s,
  member,
  cli,
}: {
  all: Client[];
  s: Snapshot;
  member: string;
  cli?: string;
}) {
  const bound = Object.hasOwn(s.codex, member) ? s.codex[member] : undefined;
  const client = clientOf(s, member, all),
    c = all.find((c) => c.id === client);
  async function set(value: string) {
    try {
      await call("set_client", { agent: member, client: value });
      refresh();
    } catch (e) {
      showError(e);
    }
  }
  return (
    <div className="receiver">
      <label>
        客户端
        <select
          aria-label="关联客户端"
          disabled={!!bound}
          value={client}
          onChange={(e) => set(e.target.value)}
        >
          <option value="">通用 CLI</option>
          {all.map((x) => (
            <option key={x.id} value={x.id}>
              {x.name}
              {x.detected ? " · 已检测到" : ""}
            </option>
          ))}
        </select>
      </label>
      {c && (
        <>
          <SkillTools c={c} member={member} key={client} />
          {c.history && (
            <Transfer
              key={member + "/" + c.id}
              client={c.id}
              member={member}
              s={s}
            />
          )}
          {(bound || s.tracking[member]) && (
            <div className="row wrap">
              <small className="grow">
                {s.tracking[member]
                  ? "跟踪中 · " +
                    (activities[s.tracking[member].state] || "等待读取") +
                    " · " +
                    s.tracking[member].thread
                  : "可定期读取此会话状态，仅同步状态给已配对设备"}
              </small>
              <button
                className="soft"
                onClick={() =>
                  call("track", {
                    client,
                    member,
                    thread: s.tracking[member] ? "" : bound?.thread,
                  })
                    .then(refresh)
                    .catch(showError)
                }
              >
                {s.tracking[member] ? "停止跟踪" : "跟踪会话"}
              </button>
            </div>
          )}
          {client !== "codex" && (
            <Native
              c={c}
              key={client + "-" + member}
              member={member}
              bound={bound}
              cli={cli}
            />
          )}
        </>
      )}
    </div>
  );
}
type Excerpt = { role: string; text: string; truncated: boolean };
function Transfer({
  client,
  member,
  s,
}: {
  client: string;
  member: string;
  s: Snapshot;
}) {
  const [list, rows] = useState<Session[]>([]),
    [selected, select] = useState(""),
    [data, set] = useState<{
      messages: Excerpt[];
      tokens?: number;
      model?: string;
    }>(),
    [draft, edit] = useState(""),
    [dest, to] = useState(""),
    [busy, wait] = useState(false),
    [notice, say] = useState("");
  async function run(job: () => Promise<void>) {
    wait(true);
    say("");
    try {
      await job();
    } catch (e) {
      say(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <details className="transfer">
      <summary>转接会话内容</summary>
      <p>
        在本机预览最近的对话，选取片段后可编辑。只会发送下方草稿，请先检查敏感内容。
      </p>
      <button
        className="soft"
        disabled={busy}
        onClick={() =>
          run(async () => {
            const items = await request<Session[]>("sessions", client);
            rows(items);
            select("");
            set(undefined);
            if (!items.length) say("没有可读取的会话");
          })
        }
      >
        <RefreshCw />
        列出会话
      </button>
      {list.length > 0 && (
        <>
          <select
            aria-label="来源会话"
            disabled={busy}
            value={selected}
            onChange={(e) => {
              select(e.target.value);
              set(undefined);
            }}
          >
            <option value="">选择来源会话</option>
            {list.map((t) => (
              <option key={t.id} value={t.id}>
                {t.title} · {t.id}
              </option>
            ))}
          </select>
          <div className="row wrap">
            <button
              disabled={busy || !selected}
              className="soft"
              onClick={() =>
                run(async () => {
                  set(await invoke("transcript", { client, thread: selected }));
                })
              }
            >
              预览最近片段
            </button>
            <button
              disabled={busy || !selected}
              onClick={() =>
                run(async () => {
                  await call("track", { client, member, thread: selected });
                  refresh();
                })
              }
            >
              跟踪所选会话
            </button>
          </div>
        </>
      )}
      {data && (
        <>
          <small>
            {data.model}　
            {typeof data.tokens === "number" ? data.tokens + " tokens" : ""}　
            {data.messages.length ? "点击片段加入草稿" : "没有可读的对话正文"}
          </small>
          <div className="session-list">
            {data.messages.map((m, i) => {
              const part =
                (m.role === "user" ? "用户" : "Agent") +
                " · " +
                m.text +
                (m.truncated ? "…（已截断）" : "");
              return (
                <button
                  key={i}
                  disabled={busy}
                  onClick={() => edit((v) => (v ? v + "\n\n" + part : part))}
                >
                  {part.slice(0, 125)}
                  {part.length > 125 ? "…" : ""}
                </button>
              );
            })}
          </div>
        </>
      )}
      {draft || data?.messages.length ? (
        <>
          <textarea
            placeholder="转接草稿"
            disabled={busy}
            rows={6}
            value={draft}
            onChange={(e) => edit(e.target.value)}
          />
          <select
            aria-label="转接给"
            disabled={busy}
            value={dest}
            onChange={(e) => to(e.target.value)}
          >
            <option value="">选择收件人</option>
            {s.agents
              .filter((a) => a.id !== member)
              .map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name} · {device(s, a.id)} · {a.id}
                </option>
              ))}
            {s.peers
              .filter((p) => p.id)
              .map((p) => (
                <option key={p.slot} value={p.slot + "/user"}>
                  {p.name} · 对端用户
                </option>
              ))}
          </select>
          <button
            className="primary"
            disabled={busy || !draft.trim() || !dest}
            onClick={() =>
              run(async () => {
                await call("send", {
                  dest,
                  text: draft,
                  expected_peer: s.peers.find((p) =>
                    dest.startsWith(p.slot + "/"),
                  )?.id,
                });
                edit("");
                say("已提交到收件箱，可在协作记录查看");
                refresh();
              })
            }
          >
            以我的身份发送
          </button>
        </>
      ) : null}
      <small>{busy ? "处理中…" : notice}</small>
    </details>
  );
}
function Native({
  c,
  member,
  bound,
  cli,
}: {
  c: Client;
  member: string;
  bound?: Snapshot["codex"][string];
  cli?: string;
}) {
  const [rows, set] = useState<Session[]>(),
    [query, find] = useState(""),
    [id, choose] = useState(""),
    [pending, busy] = useState(false),
    [message, note] = useState(""),
    [confirm, ask] = useState("");
  const canSend = c.route !== "inbox",
    manual = c.route === "hook" && !c.auto;
  async function run(fn: () => Promise<void>) {
    try {
      busy(true);
      note("");
      await fn();
    } catch (e) {
      note(String(e));
    } finally {
      busy(false);
    }
  }
  function bind(thread: string) {
    void run(async () => {
      await call("bind_session", { client: c.id, agent: member, thread });
      refresh();
      choose("");
    });
  }
  const shown = rows?.filter((t) =>
    [t.title, t.id, t.cwd]
      .join(" ")
      .toLowerCase()
      .includes(query.trim().toLowerCase()),
  );
  const states: Record<string, string> = {
    pending: "等待投递",
    sending: "正在投递",
    read: "已读，跳过提醒",
    waiting: "已进入插件或回调队列，执行状态未知",
    taken: "客户端已取走提醒",
    unknown: "投递未确认，请检查组件或手动查收。不会自动重发。",
  };
  return (
    <details className="codex-binding" open={bound ? true : undefined}>
      <summary>
        {c.name} ·{" "}
        {bound
          ? "已绑定"
          : canSend
            ? routeNames[c.route]
            : c.history
              ? "本机会话"
              : "收件箱"}
      </summary>
      {canSend ? (
        <>
          <p>
            只向选中会话投递查收提示，可能消耗模型额度。用户回复可提醒已绑定的原会话。
          </p>
          {c.route === "hook" && (
            <p>在回合结束时尝试接收。空闲时请用 Skill 主动查收。</p>
          )}
          {manual ? (
            <>
              <small>
                自动安装未通过 Windows
                验证。若客户端支持，请把下方命令设为会话结束回调，保留标准输入与输出。配置前仅能手动查收。
              </small>
              <code className="client-note">
                "{cli}" --completion-hook {c.id}
              </code>
            </>
          ) : (
            <>
              <div className="row wrap">
                {["install", "remove"].map((a, i) => (
                  <button
                    key={a}
                    className={i ? "" : "soft"}
                    disabled={pending}
                    onClick={() => ask(a)}
                  >
                    {i ? "移除" : "安装"}
                    {routeNames[c.route]}
                  </button>
                ))}
              </div>
              {confirm && (
                <div className="confirm-client">
                  <p>
                    将{confirm === "install" ? "启用" : "移除"}当前用户的{" "}
                    {c.name} {routeNames[c.route]}。使用 Agent HUD
                    开源组件，可能修改客户端配置或扩展目录，不会安装
                    MCP。会话和回调数据保存在本机。
                  </p>
                  <div className="row">
                    <button
                      disabled={pending}
                      className="primary"
                      onClick={() =>
                        run(async () => {
                          note(await request<string>(confirm, c.id));
                          ask("");
                        })
                      }
                    >
                      确认{confirm === "install" ? "安装" : "移除"}
                    </button>
                    <button onClick={() => ask("")}>取消</button>
                  </div>
                </div>
              )}
            </>
          )}
        </>
      ) : (
        <p>
          {c.history
            ? "此客户端通过 WorkPartner 收件箱协作。会话列表只供查看，不会往原应用写入消息。"
            : "请通过 dwp 或导出的 Skill 主动查收。此发行版暂不支持读取原厂会话。"}
        </p>
      )}
      {bound ? (
        <>
          <p>当前会话 · {bound.thread}</p>
          <small>{bound.status ? states[bound.status] : "等待新消息"}</small>
          <button disabled={pending} onClick={() => bind("")}>
            解除绑定
          </button>
        </>
      ) : (
        <>
          {(c.history || canSend) && (
            <>
              <p>
                {c.history
                  ? "点击后在本机解析此客户端的会话文件。最多显示 200 条历史记录和插件在线会话，状态为读取时的快照。"
                  : "仅显示本机接收回调后记录的会话。"}
              </p>
              <button
                className="soft"
                disabled={pending}
                onClick={() =>
                  run(async () => {
                    set(await request("sessions", c.id));
                    choose("");
                  })
                }
              >
                <RefreshCw />
                {pending ? "处理中…" : "读取本机会话"}
              </button>
            </>
          )}
          {rows && (
            <>
              <input
                placeholder="搜索标题、目录或会话 ID"
                value={query}
                onChange={(e) => find(e.target.value)}
              />
              <div className="session-list">
                {shown?.map((t) => (
                  <button
                    key={t.id}
                    className={t.id === id ? "active" : ""}
                    onClick={() =>
                      canSend
                        ? choose(t.id)
                        : call("track", { member, client: c.id, thread: t.id })
                            .then(refresh)
                            .catch(showError)
                    }
                  >
                    <strong>
                      {canSend ? "" : "跟踪 · "}
                      {t.title || "未命名会话"}
                    </strong>
                    <small>
                      {t.live
                        ? "插件在线 · "
                        : typeof t.state === "string"
                          ? t.state + " · "
                          : ""}
                      {t.id} {t.cwd}
                    </small>
                  </button>
                ))}
              </div>
              {!shown?.length && (
                <small>
                  未找到匹配会话。请检查客户端版本、插件或本地会话记录。
                </small>
              )}
            </>
          )}
          {canSend && (
            <>
              <label>
                目标会话 ID
                <input
                  aria-label="目标会话 ID"
                  value={id}
                  placeholder="选择会话或粘贴准确的 ID"
                  onChange={(e) => choose(e.target.value.trim())}
                />
              </label>
              <button
                className="primary"
                disabled={pending || !id}
                onClick={() => bind(id)}
              >
                绑定并启用
              </button>
            </>
          )}
        </>
      )}
      <small role="status" className="client-note">
        {message}
      </small>
    </details>
  );
}
