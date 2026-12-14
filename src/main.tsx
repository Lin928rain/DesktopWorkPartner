import { createRoot } from "react-dom/client";
import { useLayoutEffect } from "react";
import { Desktop } from "./Desktop";
import { Dock } from "./Notch";
import { useData } from "./shared";
import "./theme.css";
const dock = location.search.includes("dock");
function Root() {
  const { s, err } = useData(),
    p = s?.prefs;
  useLayoutEffect(() => {
    const el = document.documentElement;
    el.dataset.theme = p?.skin || "auto";
    el.style.colorScheme =
      p?.skin === "light" || p?.skin === "dark" ? p.skin : "light dark";
    const shade = p?.accent || "#14654d";
    const brightness =
      parseInt(shade.slice(1, 3), 16) * 0.3 +
      parseInt(shade.slice(3, 5), 16) * 0.59 +
      parseInt(shade.slice(5), 16) * 0.11;
    el.style.setProperty("--accent", shade);
    el.style.setProperty("--rim-size", (p?.rimSize ?? 1) + "px");
    el.style.setProperty("--rim-opacity", (p?.rimOpacity ?? 38) + "%");
    el.style.setProperty("--rim-color", p?.rimColor || "var(--fg)");
    el.style.setProperty("--on", brightness > 150 ? "#14231d" : "#ffffff");
  }, [p?.skin, p?.accent, p?.rimSize, p?.rimOpacity, p?.rimColor]);
  if (!s) return err ? <p>{err}</p> : null;
  return dock ? <Dock s={s} err={err} /> : <Desktop s={s} err={err} />;
}
createRoot(document.getElementById("root")!).render(<Root />);
