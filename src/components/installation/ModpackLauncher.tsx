import { useContext } from "react";
import { ModpackListContext } from '../ModpackConfigProvider';
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

interface ModpackLauncherProps {
  onInstanceChanged: () => void;
}

export default function ModpackLauncher({ onInstanceChanged }: ModpackLauncherProps) {
  const { selectedModpack } = useContext(ModpackListContext);

  const handleLaunch = async () => {
    if (!selectedModpack) return;
    try {
      await invoke("launch_modpack", { modpackId: selectedModpack.id });
      // Close the window after successfully launching
      await getCurrentWindow().close();
    } catch (err) {
      console.error("Failed to launch modpack", err);
      alert("Failed to launch the modpack. Please ensure PrismLauncher is installed.");
    }
  };

  const handleRemove = async () => {
    if (!selectedModpack) return;
    const confirmed = window.confirm(`Remove ${selectedModpack.name}? This will delete its instance.`);
    if (!confirmed) return;
    try {
      await invoke("remove_instance", { modpackId: selectedModpack.id });
      onInstanceChanged();
    } catch (err) {
      console.error("Failed to remove modpack", err);
      alert("Failed to remove the modpack.");
    }
  };

  return (
    <div className="flex flex-wrap gap-4">
      <button
        onClick={handleLaunch}
        className="flex-1 min-w-[200px] px-6 py-4 bg-emerald-700/90 hover:bg-emerald-600/90 text-white font-minecraft text-lg rounded-lg border border-emerald-600/50 shadow-[0_5px_0_0_#064e3b] hover:shadow-[0_3px_0_0_#064e3b] active:shadow-[0_1px_0_0_#064e3b] active:translate-y-1 transition-all backdrop-blur-sm"
      >
        ⚔ Launch Modpack
      </button>
      <button
        onClick={handleRemove}
        className="px-6 py-4 bg-red-700/90 hover:bg-red-600/90 text-white font-minecraft rounded-lg border border-red-600/50 shadow-[0_5px_0_0_#7f1d1d] hover:shadow-[0_3px_0_0_#7f1d1d] active:shadow-[0_1px_0_0_#7f1d1d] active:translate-y-1 transition-all backdrop-blur-sm"
      >
        ✕ Remove
      </button>
    </div>
  );
}
