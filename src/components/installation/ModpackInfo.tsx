import { useContext } from "react";
import SpotlightCard from '../SpotlightCard';
import { ModpackConfigContext } from '../ModpackConfigProvider';

export default function ModpackInfo() {
    const { name, description, author, logo_url } = useContext(ModpackConfigContext);

    return (
        <SpotlightCard 
            className="flex items-center gap-4 p-5 rounded-lg border border-slate-800/80 shadow-[0_4px_0_0_#0a0f1c]"
            spotlightColor="rgba(200, 100, 255, 0.4)"
        >
            {logo_url && (
                <div className="w-20 h-20 rounded-lg overflow-hidden flex-shrink-0 shadow-[0_4px_0_0_#0b1224] ring-2 ring-slate-900">
                    <img
                        src={logo_url}
                        alt={`${name} logo`}
                        className="w-full h-full object-cover"
                        onError={(e) => {
                            const target = e.target as HTMLImageElement;
                            target.src = "https://placehold.co/80x80/0f172a/94a3b8";
                        }}
                    />
                </div>
            )}
            <div className="flex-1 font-minecraft">
                <h2 className="text-2xl text-amber-200 drop-shadow-sm mb-2">{name || "Modpack"}</h2>
                {description && (
                    <p className="text-sm text-slate-200/90 mb-2 leading-relaxed">
                        {description}
                    </p>
                )}
                {author && (
                    <p className="text-xs uppercase tracking-wide text-amber-300/80">
                        by {author}
                    </p>
                )}
            </div>
        </SpotlightCard>
    );
}