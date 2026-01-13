import SpotlightCard from './SpotlightCard';
import { ModpackConfig } from '../types';

interface ModpackSelectorProps {
  modpacks: ModpackConfig[];
  onInstallRequest: (modpackId: string) => void;
  onLaunch: (modpackId: string) => void;
  onRemove: (modpackId: string) => void;
  installedMap: Record<string, boolean | null>;
}

export default function ModpackSelector({
  modpacks,
  onInstallRequest,
  onLaunch,
  onRemove,
  installedMap,
}: ModpackSelectorProps) {
  const resolveUrl = (url: string, modpackId: string, serverUrl: string): string => {
    // If URL is absolute, return as-is
    if (url.startsWith('http://') || url.startsWith('https://')) {
      return url;
    }

    const baseUrl = serverUrl.trim().replace(/\/$/, '');

    // Handle root-relative paths (starting with /)
    if (url.startsWith('/')) {
      return `${baseUrl}${url}`;
    }

    // Handle current directory relative paths (./)
    if (url.startsWith('./')) {
      return `${baseUrl}/modpacks/${modpackId}/${url.substring(2)}`;
    }

    // Handle parent directory relative paths (../)
    if (url.startsWith('../')) {
      // Start from modpack directory and go up for each ../
      const parts = [`modpacks`, modpackId];
      let remainingPath = url;

      while (remainingPath.startsWith('../')) {
        parts.pop(); // Go up one directory
        remainingPath = remainingPath.substring(3);
      }

      // Build the final path
      const resolvedPath = parts.length > 0
        ? `${parts.join('/')}/${remainingPath}`
        : remainingPath;

      return `${baseUrl}/${resolvedPath}`;
    }

    // Default: treat as relative to modpack directory
    return `${baseUrl}/modpacks/${modpackId}/${url}`;
  };

  const serverUrl = (window as any).__SERVER_URL__ || 'http://localhost:3000';

  return (
    <div className="grid grid-cols-2 gap-3 h-full min-h-0 w-full overflow-auto pr-2">
      {modpacks.map((modpack) => {
        const logoUrl = resolveUrl(modpack.logo_url, modpack.id, serverUrl);
        const isInstalled = installedMap[modpack.id];
        return (
          <button
            key={modpack.id}
            onClick={() => {
              if (isInstalled) {
                onLaunch(modpack.id);
              } else {
                onInstallRequest(modpack.id);
              }
            }}
            className="focus:outline-none relative group"
          >
            <SpotlightCard
              className={`flex items-center gap-3 p-3 transition-all rounded-lg border shadow-[0_4px_0_0_#0a0f1c] hover:-translate-y-0.5 ${isInstalled ? 'border-emerald-600/60' : 'border-slate-800/80'}`}
              spotlightColor="rgba(200, 100, 255, 0.4)"
            >
              <div className="relative flex-shrink-0">
                {/* Logo */}
                <div className="w-14 h-14 rounded-lg overflow-hidden shadow-[0_4px_0_0_#0b1224] ring-2 ring-slate-900">
                  <img
                    src={logoUrl}
                    alt={modpack.name}
                    className="w-full h-full object-cover"
                    onError={(e) => {
                      (e.target as HTMLImageElement).src = 'https://placehold.co/56x56/0f172a/94a3b8';
                    }}
                  />
                </div>
              </div>

              {/* Content */}
              <div className="flex-1 flex flex-col justify-center min-w-0 font-minecraft text-left">
                <h3 className="text-base text-amber-200 drop-shadow-sm line-clamp-1 mb-1.5">
                  {modpack.name}
                </h3>
                <p className="text-[10px] text-slate-200/90 line-clamp-2 leading-relaxed mb-1.5">
                  {modpack.description}
                </p>
                <p className="text-[9px] uppercase tracking-wide text-amber-300/80">
                  by {modpack.author}
                </p>
              </div>

              {/* Status badge */}
              {isInstalled && (
                <div className="flex flex-col items-center gap-1">
                  <span className="text-[9px] uppercase tracking-wide text-emerald-300/90 px-2 py-1 bg-emerald-900/30 rounded border border-emerald-600/40">
                    Installed
                  </span>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onRemove(modpack.id);
                    }}
                    className="px-2 py-1 text-xs bg-red-700/80 hover:bg-red-600/80 text-white font-minecraft rounded border border-red-600/50 shadow-[0_2px_0_0_#7f1d1d] transition-all opacity-0 group-hover:opacity-100"
                  >
                    Remove
                  </button>
                </div>
              )}
            </SpotlightCard>
          </button>
        );
      })}
    </div>
  );
}
