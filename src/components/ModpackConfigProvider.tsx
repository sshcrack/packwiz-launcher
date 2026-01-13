import { invoke } from '@tauri-apps/api/core'
import React, { useEffect } from 'react'
import { ModpackConfig, ModpackList } from '../types'
import Titlebar from './Titlebar'

export type ModpackConfigState = ModpackConfig & {
    theme: "dark" | "light",
}

export type ModpackListContextType = {
    modpacks: ModpackConfig[] | null,
    selectedModpack: ModpackConfig | null,
    selectModpack: (modpack: ModpackConfig) => void,
    loading: boolean,
    error: string | null,
    retry: () => void,
}

export const ModpackConfigContext = React.createContext<ModpackConfigState>({} as any)
export const ModpackListContext = React.createContext<ModpackListContextType>({} as any)

interface ModpackConfigProviderProps {
    children: React.ReactNode,
    serverUrl: string,
}

export default function ModpackConfigProvider({ children, serverUrl }: ModpackConfigProviderProps) {
    const [modpackList, setModpackList] = React.useState<ModpackConfig[] | null>(null)
    const [selectedModpack, setSelectedModpackState] = React.useState<ModpackConfig | null>(null)
    const [loading, setLoading] = React.useState(true)
    const [error, setError] = React.useState<string | null>(null)

    const fetchModpacks = React.useCallback(async () => {
        try {
            setLoading(true)
            setError(null)

            // Fetch the list of modpack IDs
            const list = await invoke<ModpackList>("fetch_modpack_list", {
                serverUrl
            })

            if (!list.modpacks || list.modpacks.length === 0) {
                setError("No modpacks available")
                setModpackList([])
                return
            }

            // Fetch individual modpack configs
            const configPromises = list.modpacks.map(id =>
                invoke<ModpackConfig>("fetch_modpack_config", {
                    serverUrl,
                    modpackId: id
                }).catch(err => {
                    console.error(`Failed to fetch config for modpack ${id}:`, err)
                    return null
                })
            )

            const configs = await Promise.all(configPromises)
            const validConfigs = configs.filter((config): config is ModpackConfig => config !== null)

            if (validConfigs.length === 0) {
                setError("Failed to load any modpack configurations")
                setModpackList([])
                return
            }

            if (validConfigs.length < list.modpacks.length) {
                console.warn(
                    `Loaded ${validConfigs.length} of ${list.modpacks.length} modpack configs`
                )
            }

            setModpackList(validConfigs)
            // Select the first modpack by default
            setSelectedModpackState(validConfigs[0])
        } catch (err) {
            const errorMsg = err instanceof Error ? err.message : String(err)
            setError("Failed to load modpack list: " + errorMsg)
            setModpackList([])
        } finally {
            setLoading(false)
        }
    }, [serverUrl])

    useEffect(() => {
        fetchModpacks()
    }, [fetchModpacks])

    const selectModpack = (modpack: ModpackConfig) => {
        setSelectedModpackState(modpack)
    }

    if (loading) {
        return <div className="dark h-screen w-screen flex flex-col bg-gray-50 dark:bg-gray-900 text-gray-900 dark:text-gray-100">
            <Titlebar />
            <div className="flex items-center justify-center h-screen w-screen bg-gray-900 text-gray-100">
                <div className="text-center">
                    <div className="animate-spin rounded-full h-12 w-12 border-b-2 border-blue-500 mx-auto mb-4"></div>
                    <p>Loading modpacks...</p>
                </div>
            </div>
        </div>
    }

    if (error || !selectedModpack) {
        return <div className="dark h-screen w-screen flex flex-col bg-gray-50 dark:bg-gray-900 text-gray-900 dark:text-gray-100">
            <Titlebar />
            <div className="flex items-center justify-center h-screen w-screen bg-gray-900 text-gray-100">
                <div className="text-center">
                    <p className="text-red-400 mb-4">{error || "No modpack selected"}</p>
                    <button
                        onClick={() => fetchModpacks()}
                        className="px-4 py-2 bg-blue-600 hover:bg-blue-700 text-white rounded-lg transition-colors"
                    >
                        Retry
                    </button>
                </div>
            </div>
        </div>
    }

    return (
        <ModpackListContext.Provider value={{
            modpacks: modpackList,
            selectedModpack,
            selectModpack,
            loading,
            error,
            retry: fetchModpacks
        }}>
            <ModpackConfigContext.Provider value={selectedModpack}>
                {children}
            </ModpackConfigContext.Provider>
        </ModpackListContext.Provider>
    )
}
