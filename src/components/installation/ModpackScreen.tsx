import { useContext, useState, useEffect } from "react";
import { ModpackListContext } from '../ModpackConfigProvider';
import { useInstallation } from "../../hooks";
import ModpackInfo from './ModpackInfo';
import ModpackLauncher from './ModpackLauncher.tsx';
import ModpackInstaller from './ModpackInstaller.tsx';
import InstallationScreen from './InstallationScreen';
import { invoke } from "@tauri-apps/api/core";

type ViewMode = 'info' | 'installation';

interface ModpackScreenProps {
  onInstalled?: (modpackId: string) => void;
}

export default function ModpackScreen({ onInstalled }: ModpackScreenProps) {
  const { selectedModpack } = useContext(ModpackListContext);
  const [instanceExists, setInstanceExists] = useState<boolean | null>(null);
  const [checkingInstance, setCheckingInstance] = useState(false);
  const [viewMode, setViewMode] = useState<ViewMode>('info');

  const {
    installing,
    progress,
    progressMessage,
    startInstallation,
    error,
    retryInstallation,
    resetInstallation,
    showImportDialog,
    setShowImportDialog,
    isNewInstallation
  } = useInstallation();

  useEffect(() => {
    const check = async () => {
      if (!selectedModpack) {
        setInstanceExists(null);
        return;
      }
      setCheckingInstance(true);
      try {
        const exists = await invoke<boolean>("check_instance_exists", { modpackId: selectedModpack.id });
        setInstanceExists(exists);
      } catch (err) {
        console.error("Failed to check instance", err);
        setInstanceExists(false);
      } finally {
        setCheckingInstance(false);
      }
    };
    check();
  }, [selectedModpack]);

  useEffect(() => {
    if (instanceExists && selectedModpack && onInstalled) {
      onInstalled(selectedModpack.id);
    }
  }, [instanceExists, selectedModpack, onInstalled]);

  // Switch to installation view when installation starts
  useEffect(() => {
    if (installing) {
      setViewMode('installation');
    }
  }, [installing]);

  const handleStartInstallation = () => {
    startInstallation();
    setViewMode('installation');
  };

  const handleCancelInstallation = () => {
    resetInstallation();
    setViewMode('info');
  };

  if (!selectedModpack) {
    return null;
  }

  // Show installation screen
  if (viewMode === 'installation' && installing) {
    return (
      <InstallationScreen
        progress={progress}
        progressMessage={progressMessage}
        error={error}
        onRetry={retryInstallation}
        onCancel={handleCancelInstallation}
        showImportDialog={showImportDialog}
        onImportDialogClose={() => setShowImportDialog(false)}
        isNewInstallation={isNewInstallation}
      />
    );
  }

  // Show modpack info screen
  return (
    <div className="flex-1 overflow-hidden flex flex-col p-6">
      {/* Floating Header Card */}
      <div className="flex-shrink-0 mb-6 bg-slate-950/85 backdrop-blur-xl rounded-2xl border border-amber-500/40 shadow-[0_20px_60px_rgba(0,0,0,0.5)] relative overflow-hidden">
        <div className="pointer-events-none absolute inset-0 opacity-60 mix-blend-screen" style={{
          background: 'radial-gradient(circle at 30% 20%, rgba(200,100,255,0.3), transparent 40%), radial-gradient(circle at 80% 60%, rgba(255,220,100,0.25), transparent 50%)'
        }} />
        <div className="relative px-8 py-6">
          <div className="flex items-center justify-between gap-6">
            <div className="flex-1">
              <h1 className="text-3xl font-minecraft text-amber-200 mb-2 drop-shadow-[0_2px_10px_rgba(0,0,0,0.6)]">
                {selectedModpack.name}
              </h1>
              {checkingInstance && (
                <p className="text-sm text-amber-300/80 font-minecraft flex items-center gap-2">
                  <span className="inline-block w-4 h-4 border-2 border-amber-300/30 border-t-amber-300 rounded-full animate-spin"></span>
                  Checking installation...
                </p>
              )}
              {instanceExists && !checkingInstance && (
                <div className="flex items-center gap-2">
                  <span className="w-2 h-2 bg-emerald-400 rounded-full shadow-[0_0_8px_rgba(52,211,153,0.6)]"></span>
                  <p className="text-sm text-emerald-300/90 font-minecraft">Ready to launch</p>
                </div>
              )}
              {!instanceExists && !checkingInstance && (
                <div className="flex items-center gap-2">
                  <span className="w-2 h-2 bg-slate-500 rounded-full"></span>
                  <p className="text-sm text-slate-400 font-minecraft">Not installed</p>
                </div>
              )}
            </div>
          </div>
        </div>
      </div>

      {/* Content Area */}
      <div className="flex-1 overflow-auto space-y-6">
        <ModpackInfo />

        {checkingInstance ? (
          <div className="flex items-center justify-center py-12">
            <div className="text-center">
              <div className="inline-block w-12 h-12 border-4 border-amber-500/20 border-t-amber-500 rounded-full animate-spin mb-4"></div>
              <p className="text-lg text-amber-200 font-minecraft">Checking installation...</p>
            </div>
          </div>
        ) : instanceExists ? (
          <ModpackLauncher onInstanceChanged={() => setInstanceExists(false)} />
        ) : (
          <ModpackInstaller startInstallation={handleStartInstallation} />
        )}
      </div>
    </div>
  );
}
