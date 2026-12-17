import { useState, useEffect, useCallback } from "react";
import { toggleMiniMode, toggleFreeroamMode, expandWindow } from "../api/tauri";

export function useWindow() {
  const [isMiniMode, setIsMiniMode] = useState(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get("mode") === "mini";
  });
  const [isFreeroamMode, setIsFreeroamMode] = useState(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get("mode") === "freeroam";
  });
  const [miniCharacterId, setMiniCharacterId] = useState<string | null>(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get("character");
  });

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    setIsMiniMode(params.get("mode") === "mini");
    setIsFreeroamMode(params.get("mode") === "freeroam");
    setMiniCharacterId(params.get("character"));
  }, []);

  const toggleMini = useCallback(async (selectedCharacterId?: string) => {
    await toggleMiniMode(selectedCharacterId);
  }, []);

  const toggleFreeroam = useCallback(async (selectedCharacterId?: string) => {
    await toggleFreeroamMode(selectedCharacterId);
  }, []);

  const expand = useCallback(async () => {
    await expandWindow();
  }, []);

  return { isMiniMode, isFreeroamMode, miniCharacterId, toggleMini, toggleFreeroam, expand };
}
