import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowDownToLine,
  CheckCircle2,
  RefreshCw,
  ShieldCheck,
  TriangleAlert,
} from "lucide-react";
import logo from "../icon.svg";

type Release = {
  current: string;
  latest: string;
  available: boolean;
  notes: string;
  size: number;
};
type Phase = "idle" | "checking" | "downloading" | "failed";
const setting = "workpartner.autoCheck";

export function useUpdates() {
  const [auto, setAuto] = useState(
    () => localStorage.getItem(setting) !== "off",
  );
  const [release, setRelease] = useState<Release>();
  const [phase, setPhase] = useState<Phase>("idle");
  const [error, setError] = useState("");
  const [progress, setProgress] = useState(0);
  const [checked, setChecked] = useState<Date>();
  const lock = useRef(false);
  const check = useCallback(async () => {
    if (lock.current) return;
    lock.current = true;
    setPhase("checking");
    setError("");
    try {
      const result = await invoke<Release>("check_update");
      setRelease(result);
      setChecked(new Date());
      setPhase("idle");
    } catch (e) {
      setRelease(undefined);
      setError(String(e));
      setPhase("failed");
    } finally {
      lock.current = false;
    }
  }, []);
  useEffect(() => {
    if (!auto) return;
    const timer = window.setTimeout(check, 1200);
    const periodic = window.setInterval(check, 12 * 3600 * 1000);
    return () => {
      clearTimeout(timer);
      clearInterval(periodic);
    };
  }, [auto, check]);
  useEffect(() => {
    const subscription = listen<number>("update-progress", (e) =>
      setProgress(e.payload),
    );
    return () => {
      void subscription.then((off) => off());
    };
  }, []);
  async function install() {
    if (!release?.available || lock.current) return;
    lock.current = true;
    setError("");
    setProgress(0);
    setPhase("downloading");
    try {
      await invoke("install_update", { version: release.latest });
    } catch (e) {
      lock.current = false;
      setError(String(e));
      setPhase("failed");
    }
  }
  function toggle() {
    localStorage.setItem(setting, auto ? "off" : "on");
    setAuto(!auto);
  }
  return {
    auto,
    toggle,
    release,
    phase,
    error,
    progress,
    checked,
    check,
    install,
  };
}

export function Updates({
  u,
  current,
}: {
  u: ReturnType<typeof useUpdates>;
  current?: string;
}) {
  const { release: r, phase } = u;
  const loading = phase === "checking",
    installing = phase === "downloading";
  const title = loading
    ? "正在检查更新…"
    : installing
      ? u.progress < 100
        ? "正在下载 " + u.progress + "%"
        : "正在校验并重启…"
      : u.error
        ? r
          ? "更新未完成"
          : "无法检查更新"
        : r?.available
          ? "发现新版本 v" + r.latest
          : r
            ? r.latest === r.current
              ? "已是最新版本"
              : "当前版本高于公开稳定版"
            : "检查是否有新版本";
  return (
    <>
      <section className="banner version-banner">
        <span className="tag">
          <ShieldCheck /> Windows x64　·　稳定版
        </span>
        <h2>
          WorkPartner <span>v{current || r?.current}</span>
        </h2>
        <p>通过 GitHub Releases 获取版本和更新说明</p>
        <img src={logo} alt="" />
      </section>
      <section className="sheet pad versions">
        <div className="row wrap">
          <div className="grow" role="status">
            <strong className="row">
              {u.error ? (
                <TriangleAlert />
              ) : loading || installing ? (
                <RefreshCw className="spin" />
              ) : r?.available ? (
                <ArrowDownToLine />
              ) : r ? (
                <CheckCircle2 />
              ) : null}
              {title}
            </strong>
            <small>
              {r ? "最新稳定版 v" + r.latest + "　·　" : ""}
              {u.checked
                ? "上次检查 " + u.checked.toLocaleString()
                : "仅在你点击更新后安装"}
            </small>
          </div>
          <button
            disabled={installing || loading}
            className={r?.available ? "soft" : "primary"}
            onClick={u.check}
          >
            <RefreshCw />
            检查更新
          </button>
          {r?.available && (
            <button
              className="primary"
              disabled={loading || installing}
              onClick={u.install}
            >
              <ArrowDownToLine />
              {installing ? "更新中" : "一键更新并重启"}
            </button>
          )}
        </div>
        {installing && <progress max={100} value={u.progress} />}
        {u.error && <p role="alert">{u.error}</p>}
        {r?.available && (
          <p className="help">
            下载 {(r.size / 1048576).toFixed(1)}{" "}
            MB，校验签名和文件后更新桌面端与
            dwp.exe。请先保存工作，完成后自动重启。
          </p>
        )}
        <hr />
        <label className="row auto-check">
          <input type="checkbox" checked={u.auto} onChange={u.toggle} />
          启动时及运行期间每 12 小时自动检查，仅提示新版本
        </label>
      </section>
      {r && (
        <>
          <h3>v{r.latest}　更新说明</h3>
          <section className="sheet pad update-notes">{r.notes}</section>
        </>
      )}
    </>
  );
}
