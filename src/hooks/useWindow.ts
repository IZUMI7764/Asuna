import { useState, useEffect, useCallback } from "react";
import { toggleMiniMode, expandWindow } from "../api/tauri";

export function useWindow() {
  const [isMiniMode, setIsMiniMode] = useState(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get("mode") === "mini";
  });
  const [miniCharacterId, setMiniCharacterId] = useState<string | null>(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get("character");
  });

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    setIsMiniMode(params.get("mode") === "mini");
    setMiniCharacterId(params.get("character"));
  }, []);

  const toggleMini = useCallback(async (selectedCharacterId?: string) => {
    await toggleMiniMode(selectedCharacterId);
  }, []);

  const expand = useCallback(async () => {
    await expandWindow();
  }, []);

  return { isMiniMode, miniCharacterId, toggleMini, expand };
}
