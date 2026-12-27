import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import defaultLogo from "../core/assets/icon.png";
import { type Look, Show, colours, font, lettering } from "./art";
import stone from "./stone.png";

type Start = {
  config: { name: string; author: string; description: string; logo_url: string; theme: string; background: string; look?: Look } | null;
  problem: string | null;
  folder: string | null;
  has_prism: boolean;
  /** Where the shortcuts lie, as in "Also on the desktop" */
  places: string;
};
type Failure = { message: string; detail: string; log: string };
type Step =
  | { at: "ready" }
  | { at: "running"; part: number; text: string }
  | { at: "failed"; failure: Failure }
  | { at: "done"; problem?: string };

const TEXTURES = "https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/block";

export default function App() {
  const [start, setStart] = useState<Start>();
  const [folder, setFolder] = useState<string | null>(null);
  const [hasPrism, setHasPrism] = useState(false);
  const [step, setStep] = useState<Step>({ at: "ready" });
  const [title, setTitle] = useState<Awaited<ReturnType<typeof lettering>>>();
  const stage = useRef<HTMLDivElement>(null);
  const show = useRef<Show>(null);

  useEffect(() => {
    invoke<Start>("start").then((start) => {
      setStart(start);
      setFolder(start.folder);
      setHasPrism(start.has_prism);
    });
  }, []);

  // The window opens with its art in place instead of filling up before the player's eyes.
  useEffect(() => {
    if (!start) return;
    const look = start.config?.look;
    const waiting: Promise<unknown>[] = [];
    if (look && stage.current) {
      show.current = new Show(stage.current, look);
      waiting.push(show.current.start());
      if (look.lettering) waiting.push(lettering(look.lettering, look.layout === "center" ? 560 : 420).then(setTitle));
      if (look.font) waiting.push(font(look.font));
    }
    Promise.allSettled(waiting)
      .then(() => invoke("ready"))
      .then(() => show.current?.go());
  }, [start]);

  const [keys, setKeys] = useState(false);
  useEffect(() => addEventListener("keydown", () => setKeys(true), { once: true }), []);

  if (!start) return null;
  const { config, problem } = start;
  const look = config?.look;

  async function use(folder: string | null) {
    setHasPrism(await invoke<boolean>("has_prism", { folder }));
    setFolder(folder);
  }

  async function choose() {
    const chosen = await open({ directory: true, title: "Folder of Prism Launcher, or for a portable one" });
    if (chosen) await use(chosen);
  }

  async function install() {
    setStep({ at: "running", part: 0, text: "" });
    show.current?.leaveVideo();
    const progress = new Channel<[number, string]>(([part, text]) =>
      setStep((step) => (step.at === "running" ? { at: "running", part, text } : step)),
    );
    try {
      await invoke("run", { folder, progress });
      setStep({ at: "done" });
    } catch (failure) {
      setStep({ at: "failed", failure: failure as Failure });
    }
  }

  // The bundled texture shows until the chosen one is there, and stays when that cannot be loaded.
  const block = /^\w+$/.test(config?.background ?? "") ? `url(${TEXTURES}/${config!.background}.png), ` : "";
  const layout = look && (["foot", "center"].includes(look.layout) ? look.layout : "edge");
  const main = look
    ? { className: `look ${layout} ${look.style === "pixel" ? "pixel" : ""} ${keys ? "keys" : ""}`, style: colours(look) }
    : { "data-theme": config?.theme === "light" ? "light" : "dark", style: { backgroundImage: `${block}url(${stone})` } };

  return (
    <main {...main} data-step={step.at}>
      {look && <div className="stage" ref={stage} />}
      <section>
        <header>
          {!look && (
            <img src={config?.logo_url || defaultLogo} alt="" onError={(e) => e.currentTarget.src !== defaultLogo && (e.currentTarget.src = defaultLogo)} />
          )}
          <div>
            <h1>{title ? <img src={title.src} style={{ width: title.width }} className={title.pixels ? "pixels" : ""} alt={config?.name} /> : (config?.name ?? "Modpack Installer")}</h1>
            {!look && config?.author && <p className="quiet">by {config.author}</p>}
          </div>
        </header>
        {config?.description && step.at === "ready" && <p className="description">{config.description}</p>}
        <div className="controls">

        {problem && <p className="error">{problem}</p>}

        {!problem && step.at === "ready" && (
          <>
            <button className="main" onClick={install} autoFocus>
              Install
            </button>
            <details>
              <summary>Options</summary>
              <div>
                <p className={hasPrism ? "prism there" : "prism"}>
                  <span>Prism Launcher</span>
                  <span>{hasPrism ? "Found" : "Will be installed"}</span>
                </p>
                {folder && <code>{folder}</code>}
                <div className="choice">
                  <button onClick={choose}>Choose folder…</button>
                  {folder && <button onClick={() => use(null)}>Default</button>}
                </div>
              </div>
            </details>
          </>
        )}

        {step.at === "running" && (
          <div role="status">
            <progress value={step.part} />
            <p>{step.text}</p>
          </div>
        )}

        {step.at === "done" && (
          <>
            <p>Installed. Also {start.places}.</p>
            <p className="quiet">Sign in to Microsoft in Prism Launcher the first time.</p>
            <button className="main" autoFocus onClick={() => invoke("play_pack").catch((problem) => setStep({ at: "done", problem: String(problem) }))}>
              Play
            </button>
            {step.problem && <p className="error">{step.problem}</p>}
          </>
        )}

        {step.at === "failed" && (
          <>
            <p className="error">{step.failure.message}</p>
            <button className="main" onClick={install} autoFocus>
              Try again
            </button>
            <p className="quiet small">
              {step.failure.detail}
              <code>{step.failure.log}</code>
            </p>
            <div>
              <button onClick={() => invoke("show_log")}>Show log</button>
              <button onClick={() => setStep({ at: "ready" })}>Back</button>
            </div>
          </>
        )}
        </div>
      </section>
      {look?.note && <footer>{look.note}</footer>}
    </main>
  );
}
