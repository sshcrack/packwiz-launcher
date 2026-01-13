import { useContext, useMemo, useEffect, useState } from "react";
import Titlebar from "./components/Titlebar";
import { ModpackConfigContext, ModpackListContext } from './components/ModpackConfigProvider';
import { ModpackScreen } from "./components/installation";
import ModpackSelector from './components/ModpackSelector';
import { motion } from "framer-motion";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

function App() {
  const { theme, logo_url } = useContext(ModpackConfigContext);
  const { modpacks, selectedModpack, selectModpack } = useContext(ModpackListContext);
  const [installedMap, setInstalledMap] = useState<Record<string, boolean | null>>({});

  useEffect(() => {
    const checkAll = async () => {
      if (!modpacks) return;
      const newMap: Record<string, boolean | null> = {};
      for (const modpack of modpacks) {
        try {
          const exists = await invoke<boolean>("check_instance_exists", { modpackId: modpack.id });
          newMap[modpack.id] = exists;
        } catch (err) {
          console.error(`Failed to check instance for ${modpack.id}`, err);
          newMap[modpack.id] = false;
        }
      }
      setInstalledMap(newMap);
    };
    checkAll();
  }, [modpacks]);
  // Set favicon from logo_url if available
  useEffect(() => {
    if (logo_url) {
      const link = document.querySelector("link[rel~='icon']") as HTMLLinkElement;
      if (link) {
        link.href = logo_url;
      } else {
        const newLink = document.createElement('link');
        newLink.rel = 'icon';
        newLink.href = logo_url;
        document.head.appendChild(newLink);
      }
    }
  }, [logo_url]);

  const selectorTexture = useMemo(() => {
    const bookshelf = "bookshelf";
    return `https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/block/${bookshelf}.png`;
  }, []);

  const handleInstallRequest = (modpackId: string) => {
    const modpack = modpacks?.find(m => m.id === modpackId);
    if (modpack) {
      selectModpack(modpack);
    }
  };

  const handleLaunch = async (modpackId: string) => {
    try {
      await invoke("launch_modpack", { modpackId });
      await getCurrentWindow().close();
    } catch (err) {
      console.error("Failed to launch modpack", err);
      alert("Failed to launch the modpack. Please ensure PrismLauncher is installed.");
    }
  };

  const handleRemove = async (modpackId: string) => {
    const modpack = modpacks?.find(m => m.id === modpackId);
    if (!modpack) return;
    const confirmed = window.confirm(`Remove ${modpack.name}? This will delete its instance.`);
    if (!confirmed) return;
    try {
      await invoke("remove_instance", { modpackId });
      setInstalledMap(prev => ({ ...prev, [modpackId]: false }));
    } catch (err) {
      console.error("Failed to remove modpack", err);
      alert("Failed to remove the modpack.");
    }
  };

  return (
    <div className={`${theme === "dark" && "dark"} h-screen w-screen flex flex-col bg-gray-50 dark:bg-gray-900 text-gray-900 dark:text-gray-100`}>
      <Titlebar />
      <main
        className="h-full w-full p-6 relative overflow-hidden flex flex-col"
        style={{
          backgroundImage: `radial-gradient(circle at 20% 20%, rgba(255,240,200,0.10), transparent 45%), radial-gradient(circle at 80% 35%, rgba(120,200,255,0.12), transparent 50%), linear-gradient(135deg, rgba(8,12,24,0.92), rgba(12,18,36,0.92)), url(${selectorTexture})`,
          imageRendering: "pixelated",
          backgroundSize: "96px",
          backgroundAttachment: "fixed"
        }}
      >
        <div className="pointer-events-none absolute inset-0 overflow-hidden">
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/enchanted_book.png" alt="enchanted book" className="absolute w-12 h-12" style={{ top: '8%', left: '6%', imageRendering: 'pixelated' }} animate={{ y: [0, -15, 0], rotate: [0, -6, 0] }} transition={{ repeat: Infinity, duration: 6, ease: 'easeInOut' }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/golden_apple.png" alt="golden apple" className="absolute w-10 h-10" style={{ top: '12%', right: '8%', imageRendering: 'pixelated' }} animate={{ y: [0, -12, 0], rotate: [0, 8, 0] }} transition={{ repeat: Infinity, duration: 5, ease: 'easeInOut', delay: 0.7 }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/amethyst_shard.png" alt="amethyst shard" className="absolute w-11 h-11" style={{ bottom: '18%', left: '10%', imageRendering: 'pixelated' }} animate={{ y: [0, -16, 0], rotate: [0, -10, 0] }} transition={{ repeat: Infinity, duration: 7, ease: 'easeInOut', delay: 1.2 }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/experience_bottle.png" alt="experience bottle" className="absolute w-10 h-10" style={{ bottom: '22%', right: '10%', imageRendering: 'pixelated' }} animate={{ y: [0, -13, 0], rotate: [0, 7, 0] }} transition={{ repeat: Infinity, duration: 6.5, ease: 'easeInOut', delay: 0.4 }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/lapis_lazuli.png" alt="lapis lazuli" className="absolute w-9 h-9" style={{ top: '35%', right: '5%', imageRendering: 'pixelated' }} animate={{ y: [0, -11, 0], rotate: [0, -5, 0] }} transition={{ repeat: Infinity, duration: 5.5, ease: 'easeInOut', delay: 1.5 }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/diamond.png" alt="diamond" className="absolute w-10 h-10" style={{ top: '50%', left: '3%', imageRendering: 'pixelated' }} animate={{ y: [0, -14, 0], rotate: [0, 6, 0] }} transition={{ repeat: Infinity, duration: 6.2, ease: 'easeInOut', delay: 0.9 }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/emerald.png" alt="emerald" className="absolute w-9 h-9" style={{ bottom: '8%', right: '22%', imageRendering: 'pixelated' }} animate={{ y: [0, -12, 0], rotate: [0, -7, 0] }} transition={{ repeat: Infinity, duration: 5.8, ease: 'easeInOut', delay: 1.8 }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/ender_pearl.png" alt="ender pearl" className="absolute w-10 h-10" style={{ top: '25%', left: '88%', imageRendering: 'pixelated' }} animate={{ y: [0, -13, 0], rotate: [0, 9, 0] }} transition={{ repeat: Infinity, duration: 6.8, ease: 'easeInOut', delay: 0.2 }} />
          <motion.img src="https://raw.githubusercontent.com/InventivetalentDev/minecraft-assets/1.21.5/assets/minecraft/textures/item/netherite_ingot.png" alt="netherite ingot" className="absolute w-11 h-11" style={{ bottom: '35%', left: '15%', imageRendering: 'pixelated' }} animate={{ y: [0, -15, 0], rotate: [0, -8, 0] }} transition={{ repeat: Infinity, duration: 7.2, ease: 'easeInOut', delay: 1.1 }} />
        </div>
        <div className="w-full h-full flex flex-col relative z-10">
          <div className="flex-shrink-0 mb-4 bg-slate-950/85 px-5 py-4 rounded-lg backdrop-blur-xl border border-amber-500/40 shadow-[0_8px_30px_rgba(0,0,0,0.5)] relative overflow-hidden">
            <div className="pointer-events-none absolute inset-0 opacity-70 mix-blend-screen" style={{
              background: 'radial-gradient(circle at 25% 15%, rgba(200,100,255,0.35), transparent 35%), radial-gradient(circle at 85% 55%, rgba(255,220,100,0.28), transparent 50%)'
            }} />
            <div className="text-[10px] uppercase tracking-[0.3em] text-amber-300/70 font-minecraft pb-2 border-b border-amber-500/30">
              ✦ ᔑ リ ↸ ᓭ ╎ !¡ ᒲ ∷ ᒷ ʖ Ⅱ ⚍ ᔑ ╎ ᒷ  ✦
            </div>
            <h1
              className="mt-2 text-2xl sm:text-3xl font-minecraft text-amber-200 mb-1 drop-shadow-[0_2px_10px_rgba(0,0,0,0.6)]"
            >
              Select a Modpack
            </h1>
            <p
              className="text-xs sm:text-sm text-slate-100 drop-shadow-[0_1px_8px_rgba(0,0,0,0.5)] font-minecraft"
            >
              Choose which modpack to install
            </p>
          </div>

          <div className="flex-1 overflow-hidden">
            <div className="h-full overflow-auto pr-1">
              {modpacks && (
                <ModpackSelector
                  modpacks={modpacks}
                  onInstallRequest={handleInstallRequest}
                  onLaunch={handleLaunch}
                  onRemove={handleRemove}
                  installedMap={installedMap}
                />
              )}
            </div>
          </div>

          {selectedModpack && (
            <ModpackScreen
              onInstalled={(modpackId) => {
                setInstalledMap(prev => ({ ...prev, [modpackId]: true }));
              }}
            />
          )}
        </div>
      </main>
    </div>
  );
}

export default App;

