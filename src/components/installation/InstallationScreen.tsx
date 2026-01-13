import { useContext } from "react";
import { ModpackListContext } from '../ModpackConfigProvider';
import ImportDialog from "../ImportDialog";

interface InstallationScreenProps {
  progress: number;
  progressMessage: string;
  error?: string | null;
  onRetry?: () => void;
  onCancel?: () => void;
  showImportDialog: boolean;
  onImportDialogClose: () => void;
  isNewInstallation: boolean;
}

export default function InstallationScreen({
  progress,
  progressMessage,
  error,
  onRetry,
  onCancel,
  showImportDialog,
  onImportDialogClose,
  isNewInstallation
}: InstallationScreenProps) {
  const { selectedModpack } = useContext(ModpackListContext);
  const isError = !!error;
  const isComplete = progress >= 1 && !error;

  if (!selectedModpack) {
    return null;
  }

  return (
    <div className="flex-1 overflow-hidden flex items-center justify-center p-8">
      <div className="w-full max-w-2xl">
        {/* Floating Installation Card */}
        <div className="bg-slate-950/85 backdrop-blur-xl rounded-2xl border border-amber-500/40 shadow-[0_20px_60px_rgba(0,0,0,0.6)] relative overflow-hidden">
          {/* Gradient Overlay */}
          <div className="pointer-events-none absolute inset-0 opacity-60 mix-blend-screen" style={{
            background: 'radial-gradient(circle at 30% 20%, rgba(200,100,255,0.3), transparent 40%), radial-gradient(circle at 80% 60%, rgba(255,220,100,0.25), transparent 50%)'
          }} />

          {/* Content */}
          <div className="relative p-8">
            {/* Header */}
            <div className="text-center mb-8">
              <div className="inline-block px-4 py-1 mb-4 text-xs text-amber-200/80 font-minecraft bg-slate-800/40 rounded-full border border-slate-700/60">
                {selectedModpack.name}
              </div>
              <h1 className="text-3xl font-minecraft text-amber-200 mb-2 drop-shadow-[0_2px_10px_rgba(0,0,0,0.6)]">
                {isError ? "Installation Failed" : isComplete ? "Installation Complete!" : "Installing Modpack"}
              </h1>
              {!isError && !isComplete && (
                <p className="text-sm text-slate-400 font-minecraft">Please wait while we set everything up...</p>
              )}
            </div>

            {/* Progress Section */}
            {!isError && (
              <div className="mb-8">
                <div className="w-full bg-slate-800/60 rounded-full h-4 overflow-hidden shadow-inner border border-slate-700/50">
                  <div
                    className="bg-gradient-to-r from-amber-500 via-amber-400 to-amber-300 h-full transition-all duration-300 shadow-[0_0_15px_rgba(251,191,36,0.5)]"
                    style={{ width: `${progress * 100}%` }}
                  />
                </div>
                <div className="flex justify-between items-center mt-3">
                  <p className="text-sm text-slate-300 font-minecraft">
                    {progressMessage || "Processing..."}
                  </p>
                  <span className="text-sm text-amber-300 font-minecraft font-bold">
                    {Math.round(progress * 100)}%
                  </span>
                </div>
              </div>
            )}

            {/* Error Section */}
            {isError && (
              <div className="mb-8">
                <div className="bg-red-950/40 border border-red-800/60 rounded-xl p-6 backdrop-blur-sm">
                  <div className="flex items-start gap-3 mb-4">
                    <span className="text-2xl">⚠️</span>
                    <div className="flex-1">
                      <p className="text-red-300 font-minecraft text-base mb-2">
                        {progressMessage || "Something went wrong"}
                      </p>
                      <div className="bg-black/30 rounded-lg p-3 max-h-48 overflow-auto">
                        <p className="text-red-200/80 text-xs font-mono whitespace-pre-wrap break-words">
                          {error}
                        </p>
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            )}

            {/* Success Icon */}
            {isComplete && (
              <div className="flex justify-center mb-8">
                <div className="w-20 h-20 rounded-full bg-emerald-500/20 border-2 border-emerald-400/60 flex items-center justify-center">
                  <span className="text-4xl">✓</span>
                </div>
              </div>
            )}

            {/* Action Buttons */}
            <div className="flex gap-3 justify-center">
              {isError && onRetry && (
                <button
                  onClick={onRetry}
                  className="px-8 py-3 bg-amber-600 hover:bg-amber-500 text-white font-minecraft rounded-lg border border-amber-500/50 shadow-[0_4px_0_0_#92400e] hover:shadow-[0_2px_0_0_#92400e] hover:translate-y-[2px] transition-all active:shadow-none active:translate-y-1"
                >
                  Retry Installation
                </button>
              )}
              {onCancel && (
                <button
                  onClick={onCancel}
                  className="px-8 py-3 bg-slate-700 hover:bg-slate-600 text-white font-minecraft rounded-lg border border-slate-600/50 shadow-[0_4px_0_0_#1e293b] hover:shadow-[0_2px_0_0_#1e293b] hover:translate-y-[2px] transition-all active:shadow-none active:translate-y-1"
                >
                  {isComplete ? "Continue" : "Cancel"}
                </button>
              )}
            </div>
          </div>
        </div>
      </div>

      <ImportDialog
        open={showImportDialog}
        onClose={onImportDialogClose}
        isNewInstallation={isNewInstallation}
      />
    </div>
  );
}
