import { useEffect, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import defaultLogo from "../core/assets/icon.png";
import stone from "./stone.png";

type Start = {
  config: { name: string; author: string; description: string; logo_url: string; theme: string; background: string } | null;
  problem: string | null;
  folder: string | null;
  has_prism: boolean;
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

  useEffect(() => {
    invoke<Start>("start").then((start) => {
      setStart(start);
      setFolder(start.folder);
      setHasPrism(start.has_prism);
    });
  }, []);

  if (!start) return null;
  const { config, problem } = start;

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

  return (
    <main data-theme={config?.theme === "light" ? "light" : "dark"} style={{ backgroundImage: `${block}url(${stone})` }}>
      <section>
        <header>
          <img src={config?.logo_url || defaultLogo} alt="" onError={(e) => e.currentTarget.src !== defaultLogo && (e.currentTarget.src = defaultLogo)} />
          <div>
            <h1>{config?.name ?? "Modpack Installer"}</h1>
            {config?.author && <p className="quiet">by {config.author}</p>}
          </div>
        </header>
        {config?.description && step.at === "ready" && <p className="description">{config.description}</p>}

        {problem && <p className="error">{problem}</p>}

        {!problem && step.at === "ready" && (
          <>
            <button className="main" onClick={install} autoFocus>
              Install
            </button>
            <details>
              <summary>Options</summary>
              <p>
                {folder ? (hasPrism ? "Uses Prism Launcher in" : "Puts a portable Prism Launcher into") : hasPrism ? "Uses your Prism Launcher." : "Installs Prism Launcher."}
                {folder && <code>{folder}</code>}
              </p>
              <button onClick={choose}>Choose another folder…</button>
              {folder && <button onClick={() => use(null)}>Default</button>}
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
            <p>Installed. You also find it on the desktop and in the Start menu.</p>
            <p className="quiet">The first time, sign in to Microsoft inside Prism Launcher.</p>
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
      </section>
    </main>
  );
}
