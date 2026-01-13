// Types used across the application

export type InstallType = "portable" | "prism";

export interface CardStyleProps {
  cardStyle: React.CSSProperties;
}

export interface InstallProgressMessage {
  percentage: number;
  message: string;
}

export interface ModLoader {
  type: string;
  version: string;
}

export interface ModpackConfig {
  id: string;
  name: string;
  author: string;
  description: string;
  logo_url: string;
  packwiz_url: string;
  base_pack_url: string;
  theme: 'light' | 'dark';
  background: string;
}

export interface ModpackList {
  modpacks: ModpackConfig[];
}
