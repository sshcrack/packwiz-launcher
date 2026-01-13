interface ModpackInstallerProps {
  startInstallation: () => void;
}

export default function ModpackInstaller({ startInstallation }: ModpackInstallerProps) {
  return (
    <div className="bg-slate-950/85 backdrop-blur-xl rounded-2xl border border-amber-500/40 shadow-[0_20px_60px_rgba(0,0,0,0.5)] relative overflow-hidden">
      {/* Gradient Overlay */}
      <div className="pointer-events-none absolute inset-0 opacity-50 mix-blend-screen" style={{
        background: 'radial-gradient(circle at 30% 20%, rgba(200,100,255,0.25), transparent 40%), radial-gradient(circle at 80% 60%, rgba(255,220,100,0.2), transparent 50%)'
      }} />
      
      <div className="relative p-8">
        <div className="text-center mb-8">
          <div className="inline-flex items-center justify-center w-16 h-16 mb-4 rounded-full bg-gradient-to-br from-amber-500/20 to-purple-500/20 border border-amber-500/30">
            <span className="text-3xl">📦</span>
          </div>
          <h2 className="text-2xl font-minecraft text-amber-200 mb-3 drop-shadow-[0_2px_10px_rgba(0,0,0,0.6)]">
            Ready to Install
          </h2>
          <p className="text-sm text-slate-300 leading-relaxed font-minecraft max-w-md mx-auto">
            The modpack will be installed to a portable PrismLauncher in your AppData folder.
          </p>
        </div>

        <button
          onClick={startInstallation}
          className="w-full px-8 py-4 bg-gradient-to-r from-amber-600 to-amber-500 hover:from-amber-500 hover:to-amber-400 text-white font-minecraft text-lg rounded-xl border border-amber-500/50 shadow-[0_6px_0_0_#92400e] hover:shadow-[0_3px_0_0_#92400e] hover:translate-y-[3px] transition-all active:shadow-none active:translate-y-[6px]"
        >
          Begin Installation
        </button>
      </div>
    </div>
  );
}
