import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  CSSProperties,
} from "react";
import { listen } from "@tauri-apps/api/event";
import { useLook, EyePair, Look, eyeExtent, initialLook } from "./Eyes";
import { invoke } from "@tauri-apps/api/core";
import {
  Bell,
  ChevronLeft,
  ChevronRight,
  CircleCheck,
  Folder,
  Hand,
  Mail,
  MessageCircle,
  Minus,
  Reply,
  Settings,
  Sparkles,
  SquarePen,
  TriangleAlert,
  X,
} from "lucide-react";
import {
  Snapshot,
  Msg,
  Target,
  call,
  Compose,
  Avatar,
  Files,
  label,
  device,
  taskTitle,
  running,
  brief,
  refresh,
  showError,
  time,
} from "./shared";

type Point = [number, number];
const icons = [
  Mail,
  Hand,
  Folder,
  CircleCheck,
  TriangleAlert,
  Bell,
  Sparkles,
  MessageCircle,
];
function shape(w: number, h: number) {
  // Use the same sampled Bézier contour in WebView and the native window region.
  const left: Point[] = [];
  function arc(a: Point, b: Point, c: Point, d: Point) {
    for (let i = 0; i <= 14; i++) {
      const t = i / 14,
        u = 1 - t;
      const f = (j: number) =>
        u * u * u * a[j] +
        3 * u * u * t * b[j] +
        3 * u * t * t * c[j] +
        t * t * t * d[j];
      left.push([f(0) * w, f(1) * h]);
    }
  }
  arc([0, 0], [0.1, 0], [0.11, 0.12], [0.14, 0.38]);
  arc([0.14, 0.38], [0.19, 0.8], [0.22, 1], [0.35, 1]);
  return [...left, ...left.reverse().map(([x, y]) => [w - x, y] as Point)];
}
function geometry(
  s: Snapshot,
  mode: string,
  look: Look | undefined,
  event: number,
  edge: string,
) {
  const glyph = s.prefs["glyph" + event] ?? event;
  let w = 118,
    h = 16;
  if (mode === "watch") {
    const [width, height] = eyeExtent(look || initialLook(s, ""));
    w = Math.max(146, Math.ceil((edge === "t" ? width : height) * 2.1 + 22));
    h = (edge === "t" ? height : width) + 17;
  }
  if (mode === "alert") {
    w = [136, 114, 152, 110, 122, 102, 124, 118][glyph];
    h = [30, 38, 33, 34, 37, 36, 35, 33][glyph];
  }
  return { w, h, glyph, points: shape(w, h) };
}
export function Notch({
  s,
  mode,
  look,
  event = 0,
  edge = "t",
  onOpen,
}: {
  s: Snapshot;
  mode: string;
  look?: Look;
  event?: number;
  edge?: string;
  onOpen?: () => void;
}) {
  const { w, h, glyph, points } = geometry(s, mode, look, event, edge);
  const Icon = icons[glyph];
  const cut = s.prefs.cut || "#101715";
  const light =
    parseInt(cut.slice(1, 3), 16) * 0.3 +
      parseInt(cut.slice(3, 5), 16) * 0.59 +
      parseInt(cut.slice(5), 16) * 0.11 >
    148;
  return (
    <button
      className={"notch edge-" + edge}
      onClick={onOpen}
      onMouseEnter={onOpen}
      aria-label="展开 WorkPartner"
      style={
        {
          width: w,
          height: h,
          clipPath:
            "polygon(" +
            points.map(([x, y]) => x + "px " + y + "px").join(",") +
            ")",
          background: cut,
          color: light ? "#13201e" : "white",
          "--cut": cut,
        } as CSSProperties
      }
    >
      <svg
        aria-hidden="true"
        className="notch-rim"
        viewBox={`0 0 ${w} ${h}`}
        preserveAspectRatio="none"
      >
        {/* Leave the screen-facing edge open, including when rotated. */}
        <polyline
          points={points.map(([x, y]) => x + "," + y).join(" ")}
          stroke={s.prefs.cutRimColor || "currentColor"}
          strokeWidth={(s.prefs.rimSize ?? 1) * 2}
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
      <span className="sign">
        {mode === "quiet" ? (
          <i className="rest" />
        ) : mode === "watch" ? (
          <EyePair look={look || initialLook(s, "")} />
        ) : (
          <Icon />
        )}
      </span>
    </button>
  );
}
function useNative(
  s: Snapshot,
  edge: string,
  mode: string,
  view: string,
  changed: string,
) {
  const [ready, setReady] = useState(false);
  const monitor = s.prefs.monitor || 0;
  useEffect(() => {
    const place = () =>
      invoke("anchor", { edge, monitor })
        .then(() => setReady(true))
        .catch(showError);
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [edge, monitor]);
  useLayoutEffect(() => {
    if (!ready) return;
    let frame = 0,
      prev = "",
      start = performance.now();
    function mask() {
      const scale = window.devicePixelRatio;
      const n = document.querySelector<HTMLElement>(".notch")!,
        r = n.getBoundingClientRect();
      const polygon = shape(n.offsetWidth, n.offsetHeight).map(([x, y]) => {
        const [left, top] =
          edge === "l"
            ? [r.left + y, r.bottom - x]
            : edge === "r"
              ? [r.right - y, r.top + x]
              : [r.left + x, r.top + y];
        return [Math.round(left * scale), Math.round(top * scale)];
      });
      const boxes: number[][] = [];
      if (view !== "fold") {
        document
          .querySelectorAll<HTMLElement>(".overview,.float > *")
          .forEach((el) => {
            const b = el.getBoundingClientRect();
            // The editor extends beyond its flex parent. Track each animated
            // surface directly, with enough room for its lowered shadow.
            boxes.push(
              [b.left - 18, b.top - 10, b.right + 18, b.bottom + 24].map(
                (x, i) =>
                  i < 2 ? Math.floor(x * scale) : Math.ceil(x * scale),
              ),
            );
          });
      }
      const params = { polygon, boxes },
        key = JSON.stringify(params);
      if (prev !== key) {
        prev = key;
        invoke("region", params).catch(showError);
      }
      if (performance.now() - start < 375) frame = requestAnimationFrame(mask);
    }
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      mask();
    });
    document
      .querySelectorAll(".float,.float > *,.overview,.notch")
      .forEach((el) => observer.observe(el));
    mask();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [edge, mode, view, ready, changed, monitor]);
  useEffect(() => {
    invoke("focus_editor", { active: view === "edit" })
      .then(() => {
        if (view === "edit") document.querySelector("textarea")?.focus();
      })
      .catch(showError);
  }, [view]);
}
export function Dock({ s, err }: { s: Snapshot; err: string }) {
  const [view, setView] = useState("fold"),
    [target, set] = useState<Target>(),
    [page, flip] = useState(0),
    [start, more] = useState(0);
  const close = useRef<number>(0),
    row = useRef<DOMRect | null>(null),
    panel = useRef<HTMLDivElement>(null),
    backup = useRef(s.inbox);
  const edge = s.prefs.edge || "t",
    unread = s.inbox.find((m) => !m.seen),
    event = unread?.kind ?? 0;
  const [preview, showPreview] = useState<Look>();
  useEffect(() => {
    let timer = 0;
    const off = listen<Look>("eyes-preview", ({ payload }) => {
      showPreview(payload);
      clearTimeout(timer);
      timer = window.setTimeout(() => showPreview(undefined), 5000);
    });
    return () => {
      clearTimeout(timer);
      void off.then((f) => f());
    };
  }, []);
  const screen = s.screen,
    eyes = useLook(s, screen?.actor || "");
  const look = screen?.active ? eyes.look : preview;
  const mode = look ? "watch" : screen || unread ? "alert" : "quiet",
    geo = geometry(s, mode, look, screen ? 1 : event, edge);
  useEffect(() => {
    if (!screen?.active) return;
    const indicate = () => {
      if (
        document.visibilityState === "visible" &&
        document.querySelector(".notch .iris-pair")
      )
        void call("screen", { id: screen.id, op: "visible" }).catch(() => {});
    };
    const first = requestAnimationFrame(() => requestAnimationFrame(indicate));
    const heartbeat = setInterval(indicate, 1500);
    return () => {
      cancelAnimationFrame(first);
      clearInterval(heartbeat);
    };
  }, [screen?.id, screen?.active]);
  const people = s.agents.filter((a) => running(a, s));
  const active = ["read", "edit", "pick"].includes(view),
    locked = view === "edit";
  if (!active) backup.current = s.inbox;
  const inbox = backup.current,
    offset = page < inbox.length ? page : 0;
  const queued = people.length > start ? start : 0;
  useNative(
    s,
    edge,
    mode,
    view,
    JSON.stringify([
      s.prefs,
      geo.w,
      geo.h,
      event,
      offset,
      people.length,
      inbox.length,
    ]),
  );
  function cancel() {
    clearTimeout(close.current);
  }
  function fold() {
    cancel();
    setView("closing");
  }
  function leave() {
    cancel();
    if (!locked && view !== "closing" && view !== "fold")
      close.current = window.setTimeout(fold, 500);
  }
  function open() {
    cancel();
    if (view === "fold" || view === "closing") setView("list");
  }
  function back() {
    cancel();
    setView("list");
    set(undefined);
  }
  function choose(b: HTMLElement, next: Target, edit: boolean) {
    row.current = b.getBoundingClientRect();
    cancel();
    set(next);
    setView(edit ? "edit" : "read");
    if (next.message)
      call("read", { id: next.message.id }).then(refresh).catch(showError);
  }
  useEffect(() => {
    if (view === "closing") {
      const id = setTimeout(() => {
        setView("fold");
        set(undefined);
      }, 275);
      return () => clearTimeout(id);
    }
  }, [view]);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.key === "Escape" && !e.isComposing) {
        if (active) back();
        else fold();
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [active]);
  useLayoutEffect(() => {
    const el = panel.current;
    if (!el) return;
    const from = row.current;
    const place = () => {
      const y = from ? from.top + from.height / 2 - 65 : 96;
      el.style.top =
        Math.max(
          edge === "t" ? geo.h + 12 : 16,
          Math.min(y, window.innerHeight - el.offsetHeight - 24),
        ) + "px";
    };
    place();
    const ro = new ResizeObserver(place);
    ro.observe(el);
    const n = el.querySelector<HTMLElement>(locked ? ".compose" : ".sheet");
    if (n && from && !matchMedia("(prefers-reduced-motion:reduce)").matches) {
      const r = n.getBoundingClientRect();
      n.animate(
        [
          {
            transform:
              "translate(" +
              (from.left - r.left) +
              "px," +
              (from.top - r.top) +
              "px) scale(" +
              from.width / r.width +
              "," +
              from.height / r.height +
              ")",
            opacity: 0.6,
          },
          { opacity: 1, transform: "none" },
        ],
        { duration: 280, easing: "cubic-bezier(.2,.8,.18,1)" },
      );
    }
    return () => ro.disconnect();
  }, [view]);
  const members = [
    ...s.agents,
    ...s.peers
      .filter((p) => p.id)
      .map((p) => ({
        id: p.slot + "/user",
        name: "对端用户",
        role: p.name || p.slot,
      })),
  ];
  const m = target?.message;
  return (
    <div
      className={"dock " + edge + " " + view}
      style={{ "--depth": geo.h + "px" } as CSSProperties}
      onMouseLeave={leave}
      onMouseEnter={cancel}
      onClick={(e) => {
        if (active && !(e.target as Element).closest(".float,.notch")) back();
      }}
    >
      <Notch
        s={s}
        look={look}
        mode={mode}
        event={screen ? 1 : event}
        edge={edge}
        onOpen={open}
      />
      {view !== "fold" && (
        <div className={"flight " + (active ? "deep" : "")}>
          <section
            className="overview"
            onMouseEnter={cancel}
            onMouseLeave={leave}
          >
            <div className="row">
              <strong className="grow">
                {people.length ? people.length + " 项进行中" : "WorkPartner"}
              </strong>
              <button
                className="surface"
                onClick={() => {
                  row.current = null;
                  if (!members.length) {
                    call("main", { section: "agents" });
                    fold();
                  } else setView("pick");
                }}
              >
                <SquarePen />
                {members.length ? "发消息" : "添加成员"}
              </button>
              <button
                className="surface"
                aria-label="打开设置"
                onClick={() => call("main", { section: "appearance" })}
              >
                <Settings />
              </button>
              <button className="surface" title="收起全部" onClick={fold}>
                <Minus />
              </button>
            </div>
            {screen && (
              <button
                className="surface"
                onClick={() =>
                  screen.active
                    ? call("screen", { op: "stop", id: screen.id })
                        .then(refresh)
                        .catch(showError)
                    : call("main", { section: "link" })
                }
              >
                {screen.active ? "停止分享屏幕" : "有观看请求，点击处理"}
              </button>
            )}
            {!screen && s.access.sources.length > 0 && (
              <button
                className="surface"
                onClick={() => call("main", { section: "link" })}
              >
                画面自动放行中 · 管理分享
              </button>
            )}
            {people.length > 0 && (
              <div className="sheet">
                {people.slice(queued, queued + 2).map((a) => (
                  <button
                    className="member"
                    key={a.id}
                    onClick={(e) =>
                      choose(e.currentTarget, { agent: a.id }, true)
                    }
                  >
                    <Avatar s={s} id={a.id} />
                    <span className="grow">
                      <strong>{a.name}</strong>
                      <small>
                        {taskTitle(a)} · {device(s, a.id)}
                      </small>
                    </span>
                    <ChevronRight />
                  </button>
                ))}
                {people.length > 2 && (
                  <button
                    onClick={() =>
                      more(queued + 2 >= people.length ? 0 : queued + 2)
                    }
                  >
                    切换任务
                  </button>
                )}
              </div>
            )}
            <div className="row section">
              <small className="grow">发给我的消息</small>
              {inbox.length > 3 && (
                <>
                  <button disabled={!offset} onClick={() => flip(offset - 3)}>
                    <ChevronLeft />
                  </button>
                  <small>
                    {offset / 3 + 1} / {Math.ceil(inbox.length / 3)}
                  </small>
                  <button
                    disabled={offset + 3 >= inbox.length}
                    onClick={() => flip(offset + 3)}
                  >
                    <ChevronRight />
                  </button>
                </>
              )}
            </div>
            {!inbox.length && (
              <button
                className="member surface"
                onClick={() => call("main", { section: "cli" })}
              >
                <Mail />
                <span className="grow">收件箱为空 · 查看接入指南</span>
                <ChevronRight />
              </button>
            )}
            {inbox.slice(offset, offset + 3).map((x) => (
              <button
                key={x.id}
                className={
                  "member surface " + (active && m?.id === x.id ? "gone" : "")
                }
                onClick={(e) =>
                  choose(
                    e.currentTarget,
                    { agent: x.sender, message: x },
                    false,
                  )
                }
              >
                <Avatar s={s} id={x.sender} />
                <span className="grow">
                  <strong>
                    {label(s, x.sender)} <small>{device(s, x.sender)}</small>
                  </strong>
                  <small>{brief(x)}</small>
                </span>
                {!x.seen && <i className="dot" />}
                <small>{time(x.time).slice(-5)}</small>
              </button>
            ))}
          </section>
          {active && (
            <div
              ref={panel}
              className="float"
              onMouseEnter={cancel}
              onMouseLeave={leave}
            >
              {view === "pick" ? (
                <div className="sheet pad">
                  <div className="row">
                    <strong className="grow">选择收件人</strong>
                    <button onClick={back}>
                      <X />
                    </button>
                  </div>
                  <div className="scroll">
                    {members.map((a) => (
                      <button
                        key={a.id}
                        className="member"
                        onClick={(e) =>
                          choose(e.currentTarget, { agent: a.id }, true)
                        }
                      >
                        <Avatar s={s} id={a.id} />
                        <span className="grow">
                          {a.name}
                          <small>{a.role}</small>
                        </span>
                        <small>{device(s, a.id)}</small>
                      </button>
                    ))}
                  </div>
                </div>
              ) : (
                target && (
                  <>
                    <div className="sheet pad">
                      <div className="row">
                        <Avatar s={s} id={target.agent} />
                        <strong className="grow">
                          {label(s, target.agent)}
                        </strong>
                        <small>{device(s, target.agent)}</small>
                        <button onClick={back}>
                          <X />
                        </button>
                      </div>
                      {m && (
                        <>
                          <p>{m.text}</p>
                          <div className="row wrap">
                            <Files m={m} />
                          </div>
                        </>
                      )}
                    </div>
                    {locked ? (
                      <Compose s={s} target={target} back={back} />
                    ) : (
                      <button
                        className="primary pill"
                        onClick={(e) => {
                          row.current = e.currentTarget.getBoundingClientRect();
                          setView("edit");
                        }}
                      >
                        <Reply />
                        回复
                      </button>
                    )}
                  </>
                )
              )}
            </div>
          )}
        </div>
      )}
      {err && <div className="toast">{err}</div>}
    </div>
  );
}
