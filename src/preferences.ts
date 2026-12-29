import { useSyncExternalStore } from "react";

/**
 * User interface preferences, persisted in localStorage.
 *
 * The module applies theme/accent/density to the document root immediately so CSS can switch
 * variables without prop drilling. Components subscribe with `useSettings()`.
 */
export type ThemeMode = "system" | "light" | "dark";
export type AccentColor = "blue" | "green" | "purple" | "pink" | "orange";
export type Density = "compact" | "standard";
export type DefaultPage = "processes" | "performance" | "details";
export type RefreshMs = 1000 | 1500 | 3000 | 5000;

export interface AppSettings {
  theme: ThemeMode;
  accent: AccentColor;
  density: Density;
  defaultPage: DefaultPage;
  refreshMs: RefreshMs;
}

export const DEFAULT_SETTINGS: AppSettings = {
  theme: "system",
  accent: "blue",
  density: "standard",
  defaultPage: "processes",
  refreshMs: 1500,
};

const STORAGE_KEY = "otm-settings";

function isTheme(value: unknown): value is ThemeMode {
  return value === "system" || value === "light" || value === "dark";
}

function isAccent(value: unknown): value is AccentColor {
  return value === "blue" || value === "green" || value === "purple" || value === "pink" || value === "orange";
}

function isDensity(value: unknown): value is Density {
  return value === "compact" || value === "standard";
}

function isDefaultPage(value: unknown): value is DefaultPage {
  return value === "processes" || value === "performance" || value === "details";
}

function isRefreshMs(value: unknown): value is RefreshMs {
  return value === 1000 || value === 1500 || value === 3000 || value === 5000;
}

function normalize(raw: unknown): AppSettings {
  if (!raw || typeof raw !== "object") return DEFAULT_SETTINGS;
  const value = raw as Record<string, unknown>;
  return {
    theme: isTheme(value.theme) ? value.theme : DEFAULT_SETTINGS.theme,
    accent: isAccent(value.accent) ? value.accent : DEFAULT_SETTINGS.accent,
    density: isDensity(value.density) ? value.density : DEFAULT_SETTINGS.density,
    defaultPage: isDefaultPage(value.defaultPage) ? value.defaultPage : DEFAULT_SETTINGS.defaultPage,
    refreshMs: isRefreshMs(value.refreshMs) ? value.refreshMs : DEFAULT_SETTINGS.refreshMs,
  };
}

function loadSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) return normalize(JSON.parse(raw));
  } catch {
    // Corrupt JSON or unavailable storage: use defaults.
  }
  return DEFAULT_SETTINGS;
}

let current: AppSettings = loadSettings();
const listeners = new Set<() => void>();

function applySettings(settings: AppSettings) {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  if (settings.theme === "system") root.removeAttribute("data-theme");
  else root.dataset.theme = settings.theme;
  root.dataset.accent = settings.accent;
  root.dataset.density = settings.density;
  // Keep native controls and scrollbars on the chosen scheme when it is not "follow system".
  root.style.colorScheme = settings.theme === "system" ? "" : settings.theme;
}

function subscribe(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

export function getSettings(): AppSettings {
  return current;
}

/** Updates one or more settings, remembers them, and applies them to the document immediately. */
export function updateSettings(patch: Partial<AppSettings>) {
  const next = { ...current, ...patch };
  if (
    next.theme === current.theme &&
    next.accent === current.accent &&
    next.density === current.density &&
    next.defaultPage === current.defaultPage &&
    next.refreshMs === current.refreshMs
  ) {
    return;
  }
  current = next;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(current));
  } catch {
    // Not being able to remember the choice shouldn't stop it from applying now.
  }
  applySettings(current);
  listeners.forEach((fn) => fn());
}

/** Subscribes a component to preference changes. */
export function useSettings(): AppSettings {
  return useSyncExternalStore(subscribe, getSettings, getSettings);
}

applySettings(current);