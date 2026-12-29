import { setLang, useLang, useT, type Lang } from "./i18n";
import {
  updateSettings,
  useSettings,
  type AccentColor,
  type DefaultPage,
  type Density,
  type RefreshMs,
  type ThemeMode,
} from "./preferences";

/** Each language is listed in its own name, the way language pickers usually do. */
const OPTIONS: Array<{ value: Lang; label: string }> = [
  { value: "zh", label: "简体中文" },
  { value: "en", label: "English" },
];

const THEME_OPTIONS: Array<{ value: ThemeMode; label: string }> = [
  { value: "system", label: "Follow system" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

const ACCENT_OPTIONS: Array<{ value: AccentColor; label: string; accent: true }> = [
  { value: "blue", label: "Blue", accent: true },
  { value: "green", label: "Green", accent: true },
  { value: "purple", label: "Purple", accent: true },
  { value: "pink", label: "Pink", accent: true },
  { value: "orange", label: "Orange", accent: true },
];

const DENSITY_OPTIONS: Array<{ value: Density; label: string }> = [
  { value: "standard", label: "Standard" },
  { value: "compact", label: "Compact" },
];

const PAGE_OPTIONS: Array<{ value: DefaultPage; label: string }> = [
  { value: "processes", label: "Processes" },
  { value: "performance", label: "Performance" },
  { value: "details", label: "Details" },
];

const REFRESH_OPTIONS: Array<{ value: RefreshMs; label: string }> = [
  { value: 1000, label: "1 second" },
  { value: 1500, label: "1.5 seconds" },
  { value: 3000, label: "3 seconds" },
  { value: 5000, label: "5 seconds" },
];

function ChoiceGroup<T extends string | number>({
  label,
  hint,
  value,
  options,
  onChange,
}: {
  label: string;
  hint: string;
  value: T;
  options: Array<{ value: T; label: string; accent?: boolean }>;
  onChange: (value: T) => void;
}) {
  return (
    <div className="settings-group">
      <span className="settings-label">{label}</span>
      <p className="settings-hint">{hint}</p>
      <div className="settings-options inline" role="radiogroup" aria-label={label}>
        {options.map((option) => (
          <button
            key={String(option.value)}
            type="button"
            role="radio"
            aria-checked={value === option.value}
            className={`settings-option inline ${option.accent ? "accent-option" : ""} ${
              value === option.value ? "active" : ""
            }`}
            onClick={() => onChange(option.value)}
          >
            {option.accent ? (
              <span
                className="accent-swatch"
                style={{ background: `var(--accent-${option.value})` }}
                aria-hidden="true"
              />
            ) : (
              <span className="settings-radio" aria-hidden="true" />
            )}
            {option.label}
          </button>
        ))}
      </div>
    </div>
  );
}

export default function SettingsPane() {
  const t = useT();
  const lang = useLang();
  const settings = useSettings();

  return (
    <>
      <div className="panel-header">
        <h1>{t("Settings")}</h1>
      </div>

      <div className="settings-pane">
        <div className="settings-group">
          <span className="settings-label">{t("Interface language")}</span>
          <p className="settings-hint">{t("Choose the language used by the interface. Changes apply immediately.")}</p>
          <div className="settings-options" role="radiogroup" aria-label={t("Interface language")}>
            {OPTIONS.map((option) => (
              <button
                key={option.value}
                type="button"
                role="radio"
                aria-checked={lang === option.value}
                className={`settings-option ${lang === option.value ? "active" : ""}`}
                onClick={() => setLang(option.value)}
              >
                <span className="settings-radio" aria-hidden="true" />
                {option.label}
              </button>
            ))}
          </div>
        </div>

        <ChoiceGroup
          label={t("Theme")}
          hint={t("Follow Windows or force a fixed appearance.")}
          value={settings.theme}
          options={THEME_OPTIONS.map((option) => ({ value: option.value, label: t(option.label) }))}
          onChange={(theme) => updateSettings({ theme })}
        />

        <ChoiceGroup
          label={t("Accent color")}
          hint={t("Used for selections, focus rings and active controls.")}
          value={settings.accent}
          options={ACCENT_OPTIONS.map((option) => ({
            value: option.value,
            label: t(option.label),
            accent: option.accent,
          }))}
          onChange={(accent) => updateSettings({ accent })}
        />

        <ChoiceGroup
          label={t("Interface density")}
          hint={t("Compact fits more rows and smaller text on screen.")}
          value={settings.density}
          options={DENSITY_OPTIONS.map((option) => ({ value: option.value, label: t(option.label) }))}
          onChange={(density) => updateSettings({ density })}
        />

        <ChoiceGroup
          label={t("Default page")}
          hint={t("The page opened the next time the app starts.")}
          value={settings.defaultPage}
          options={PAGE_OPTIONS.map((option) => ({ value: option.value, label: t(option.label) }))}
          onChange={(defaultPage) => updateSettings({ defaultPage })}
        />

        <ChoiceGroup
          label={t("Refresh interval")}
          hint={t("How often performance and process data refresh. Longer uses less CPU.")}
          value={settings.refreshMs}
          options={REFRESH_OPTIONS.map((option) => ({ value: option.value, label: t(option.label) }))}
          onChange={(refreshMs) => updateSettings({ refreshMs })}
        />
      </div>
    </>
  );
}