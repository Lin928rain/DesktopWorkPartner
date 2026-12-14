import { useEffect, useRef, useState } from "react";
import { emitTo } from "@tauri-apps/api/event";
import { Eye, ImagePlus, RotateCcw, Save } from "lucide-react";
import { call, eyeSets, pupils, showError, Snapshot } from "./shared";
import "./eyes.css";

type Layer = {
  shape: number;
  color: string;
  image?: string;
  w: number;
  h: number;
  x: number;
  y: number;
  rotate: number;
  flip: boolean;
  opacity: number;
};
type Pair = { frame: Layer; pupil: Layer };
export type Look = [Pair, Pair];
const dimensions = [
  [
    [15, 19],
    [20, 20],
    [21, 14],
    [18, 16],
  ],
  [
    [7, 10],
    [8, 8],
    [4, 10],
    [11, 11],
  ],
];
const names = ["眼眶", "瞳孔"];
function preset(part: number, index: number): Layer {
  const [w, h] = dimensions[part][index] || dimensions[part][0];
  return {
    shape: index,
    color: "",
    w,
    h,
    x: part,
    y: part,
    rotate: 0,
    flip: false,
    opacity: 100,
  };
}
export function initialLook(s: Snapshot, id: string): Look {
  const old = s.prefs["eyes-" + id.replace("/", "-")] || [0, 0];
  const eye = { frame: preset(0, old[0]), pupil: preset(1, old[1]) };
  return [eye, eye];
}
export function eyeKey(s: Snapshot, id: string) {
  return JSON.stringify([
    id.includes("/")
      ? s.peers.find((p) => p.slot === id.split("/")[0])?.id
      : s.device,
    id,
  ]);
}
function layer(l: Layer, part: number, right: boolean) {
  const cat = part === 0 && l.shape === 2 && !l.image;
  const style = {
    width: l.w,
    height: l.h,
    opacity: l.opacity / 100,
    transform: `translate(-50%,-50%) translate(${l.x}px,${l.y}px) rotate(${l.rotate + (cat ? (right ? -15 : 15) : 0)}deg) scaleX(${l.flip ? -1 : 1})`,
  };
  if (l.image)
    return (
      <img
        className="iris-layer"
        draggable={false}
        alt=""
        src={l.image}
        style={style}
      />
    );
  const star = part === 1 && l.shape === 3;
  return (
    <i
      className="iris-layer"
      style={{
        ...style,
        background: l.color || (part ? "var(--cut)" : "currentColor"),
        borderRadius: cat
          ? right
            ? "20% 70% 20% 70%"
            : "70% 20% 70% 20%"
          : star
            ? 0
            : !part && l.shape === 3
              ? "30%"
              : "50%",
        clipPath: star
          ? "polygon(50% 0,65% 35%,100% 50%,65% 65%,50% 100%,35% 65%,0 50%,35% 35%)"
          : undefined,
      }}
    />
  );
}
function eyeGap(look: Look) {
  return (Math.max(look[0].frame.w, look[1].frame.w) + 5) / 2;
}
export function eyeExtent(look: Look) {
  let x = 0,
    y = 0;
  look.forEach((pair, i) =>
    [pair.frame, pair.pupil].forEach((l) => {
      const a = (l.rotate * Math.PI) / 180,
        c = Math.abs(Math.cos(a)),
        s = Math.abs(Math.sin(a));
      x = Math.max(
        x,
        Math.abs((i ? 1 : -1) * eyeGap(look) + l.x) + (c * l.w + s * l.h) / 2,
      );
      y = Math.max(y, Math.abs(l.y) + (s * l.w + c * l.h) / 2);
    }),
  );
  return [Math.ceil(x * 2), Math.ceil(y * 2)];
}
export function EyePair({ look }: { look: Look }) {
  const gap = eyeGap(look);
  return (
    <span className="iris-pair" aria-hidden="true">
      {look.map((eye, i) => (
        <span
          key={i}
          className="iris-center"
          style={{ left: 32 + (i ? gap : -gap) }}
        >
          {layer(eye.frame, 0, !!i)}
          {layer(eye.pupil, 1, !!i)}
        </span>
      ))}
    </span>
  );
}
async function bitmap(file: File) {
  if (
    file.size > 8 * 1024 * 1024 ||
    !["image/png", "image/jpeg", "image/webp"].includes(file.type)
  )
    throw Error("请选择 8 MB 以内的 PNG、WebP 或 JPEG 图片");
  const bytes = new Uint8Array(await file.slice(0, 12).arrayBuffer());
  if (
    !(
      (bytes[0] === 137 &&
        bytes[1] === 80 &&
        bytes[2] === 78 &&
        bytes[3] === 71) ||
      (bytes[0] === 255 && bytes[1] === 216 && bytes[2] === 255) ||
      String.fromCharCode(...bytes.slice(8)) === "WEBP"
    )
  )
    throw Error("图片格式与文件不符");
  const img = await createImageBitmap(file);
  try {
    if (img.width * img.height > 24000000)
      throw Error("图片过大，请选用 2400 万像素以内的图片");
    const canvas = document.createElement("canvas"),
      scale = Math.min(160 / Math.max(img.width, img.height), 1);
    canvas.width = Math.max(1, Math.round(img.width * scale));
    canvas.height = Math.max(1, Math.round(img.height * scale));
    const ctx = canvas.getContext("2d")!;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    return {
      url: canvas.toDataURL("image/png"),
      ratio: img.width / img.height,
    };
  } finally {
    img.close();
  }
}
export function useLook(s: Snapshot, id: string) {
  const key = eyeKey(s, id);
  const [draft, set] = useState<{ key: string; look: Look; dirty: boolean }>();
  useEffect(() => {
    let live = true;
    call<Look | null>("eye_get", { key })
      .then(async (result) => {
        if (!result && id && !s.prefs["eyes-" + id.replace("/", "-")])
          result = await call<Look | null>("eye_get", { key: eyeKey(s, "") });
        if (live)
          set({ key, look: result || initialLook(s, id), dirty: false });
      })
      .catch(showError);
    return () => {
      live = false;
    };
  }, [key]);
  const active = draft?.key === key ? draft : undefined;
  return {
    key,
    ready: !!active,
    look: active?.look || initialLook(s, id),
    dirty: active?.dirty,
    change: (look: Look) => set({ key, look, dirty: true }),
    save: async () => {
      if (!active) return;
      await call("eye_set", { key, look: active.look });
      set((prev) => (prev === active ? { ...active, dirty: false } : prev));
    },
  };
}
export function Eyes({
  s,
  state,
  watch,
}: {
  s: Snapshot;
  state: ReturnType<typeof useLook>;
  watch?: () => void;
}) {
  const [side, select] = useState(0),
    [part, edit] = useState(0),
    [busy, setBusy] = useState(false),
    [note, say] = useState("");
  const last = useRef(0);
  useEffect(
    () => () => {
      last.current++;
    },
    [],
  );
  const { look, change } = state;
  const field = part ? "pupil" : "frame";
  const current = look[side === 2 ? 1 : 0][field];
  const cut = s.prefs.cut || "#101715";
  const light =
    [1, 3, 5].reduce(
      (n, i, j) => n + parseInt(cut.slice(i, i + 2), 16) * [0.3, 0.59, 0.11][j],
      0,
    ) > 148;
  const ink = light ? "#13201e" : "#ffffff";
  function patch(delta: Partial<Layer>) {
    change(
      look.map((eye, i) =>
        side && side !== i + 1
          ? eye
          : { ...eye, [field]: { ...eye[field], ...delta } },
      ) as Look,
    );
    say("");
    watch?.();
  }
  async function upload(file: File) {
    const token = ++last.current;
    setBusy(true);
    try {
      const { url, ratio } = await bitmap(file);
      if (last.current !== token) return;
      const n = part ? 10 : 21;
      patch({
        ...preset(part, 0),
        image: url,
        w: Math.max(1, Math.round(n * Math.min(1, ratio))),
        h: Math.max(1, Math.round(n * Math.min(1, 1 / ratio))),
      });
    } catch (e) {
      showError(e);
    } finally {
      setBusy(false);
    }
  }
  async function preview() {
    watch?.();
    try {
      await emitTo("dock", "eyes-preview", look);
      say("正在刘海试戴，5 秒后恢复");
    } catch (e) {
      showError(e);
    }
  }
  function range(
    label: string,
    key: "w" | "h" | "x" | "y" | "rotate" | "opacity",
    min: number,
    max: number,
    unit = "",
  ) {
    return (
      <label>
        {label}
        <output>
          {current[key]}
          {unit}
        </output>
        <input
          aria-label={names[part] + label}
          type="range"
          min={min}
          max={max}
          value={current[key]}
          onChange={(e) => patch({ [key]: +e.target.value })}
        />
      </label>
    );
  }
  return (
    <div className="iris-editor">
      <div
        className="iris-stage"
        style={
          {
            height: Math.max(130, 3 * eyeExtent(look)[1] + 44),
            background: cut,
            color: ink,
            "--cut": cut,
          } as React.CSSProperties
        }
      >
        <EyePair look={look} />
        <small>局部放大 × 3</small>
      </div>
      <fieldset disabled={!state.ready || busy}>
        <div className="row wrap">
          <span className="iris-tabs">
            {["双眼", "左眼", "右眼"].map((n, i) => (
              <button
                key={i}
                aria-pressed={side === i}
                onClick={() => select(i)}
              >
                {n}
              </button>
            ))}
          </span>
          <span className="grow" />
          <span className="iris-tabs">
            {names.map((n, i) => (
              <button key={i} aria-pressed={part === i} onClick={() => edit(i)}>
                {n}
              </button>
            ))}
          </span>
        </div>
        <div className="row wrap iris-tools">
          <select
            aria-label={names[part] + "形状"}
            value={current.image ? "custom" : current.shape}
            onChange={(e) =>
              patch({ ...preset(part, +e.target.value), image: undefined })
            }
          >
            {current.image && (
              <option disabled value="custom">
                自定义图片
              </option>
            )}
            {(part ? pupils : eyeSets).map((n, i) => (
              <option key={i} value={i}>
                {n}
              </option>
            ))}
          </select>
          {current.image ? (
            <button
              onClick={() => patch({ ...preset(part, 0), image: undefined })}
            >
              移除图片
            </button>
          ) : (
            <input
              type="color"
              title="图层颜色"
              aria-label={names[part] + "颜色"}
              value={current.color || (part ? cut : ink)}
              onChange={(e) => patch({ color: e.target.value })}
            />
          )}
          <label className="iris-file">
            <ImagePlus />
            {current.image ? "替换" : "上传"}
            {names[part]}
            <input
              aria-label={"上传" + names[part]}
              type="file"
              accept="image/png,image/jpeg,image/webp"
              onChange={(e) => {
                const f = e.target.files?.[0];
                e.target.value = "";
                if (f) void upload(f);
              }}
            />
          </label>
          <button
            className={current.flip ? "active" : ""}
            aria-pressed={current.flip}
            onClick={() => patch({ flip: !current.flip })}
          >
            水平翻转
          </button>
        </div>
        <small>
          支持透明 PNG、WebP 和 JPEG，单张 8 MB 以内。图片仅保存在本机。
        </small>
        <div className="iris-ranges">
          {range("宽度", "w", 1, 26)}
          {range("高度", "h", 1, 28)}
          {range("水平偏移", "x", -12, 12)}
          {range("垂直偏移", "y", -12, 12)}
          {range("旋转", "rotate", -180, 180, "°")}
          {range("不透明度", "opacity", 0, 100, "%")}
        </div>
        <div className="row wrap">
          <button className="soft" onClick={preview}>
            <Eye />
            试戴 5 秒
          </button>
          <button
            title="重置双眼"
            onClick={() => {
              change(initialLook({ ...s, prefs: {} }, ""));
              say("");
              watch?.();
            }}
          >
            <RotateCcw />
            重置
          </button>
          <span className="grow" />
          <button
            className="primary"
            disabled={!state.dirty}
            onClick={async () => {
              try {
                await state.save();
                say("眼睛样式已保存");
              } catch (e) {
                showError(e);
              }
            }}
          >
            <Save />
            保存样式
          </button>
        </div>
      </fieldset>
      <small role="status">
        {note ||
          (state.dirty
            ? "尚未保存，请在切换成员或页面前保存。"
            : "仅预览外观，不会读取屏幕。")}
      </small>
    </div>
  );
}
