import { useState } from "react";
import type { AppStatus } from "./api";
import { useMessages } from "./i18n";

const PRESETS = [500, 1000, 5000, 10000];
const UNLIMITED = 0;
const MAX_LIMIT = 1_000_000;

export function formatBytes(bytes: number) {
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${value < 10 && unit > 0 ? value.toFixed(1) : Math.ceil(value)} ${units[unit]}`;
}

export default function LimitSetting(props: {
  status: AppStatus;
  busy: boolean;
  onChange: (limit: number) => void;
}) {
  const t = useMessages();
  const { status, busy } = props;
  const { limit, total, diskBytes, imageBytes } = status;
  const isPreset = limit === UNLIMITED || PRESETS.includes(limit);
  const [custom, setCustom] = useState<string | null>(null);
  // A lower limit deletes records at once, so it waits here for confirmation.
  const [unconfirmed, setUnconfirmed] = useState<number | null>(null);
  const customText = custom ?? (isPreset ? null : String(limit));
  const customValue = Number(customText);
  const customValid =
    Number.isInteger(customValue) &&
    customValue >= 1 &&
    customValue <= MAX_LIMIT;

  function apply(next: number) {
    setUnconfirmed(null);
    setCustom(null);
    if (next !== limit) props.onChange(next);
  }
  function choose(next: number) {
    if (next !== UNLIMITED && next < total) setUnconfirmed(next);
    else apply(next);
  }

  const used =
    imageBytes > 0
      ? t.usageWithImages(formatBytes(diskBytes), formatBytes(imageBytes))
      : t.usage(formatBytes(diskBytes));
  let usage = t.usageOnly(used);
  if (limit === UNLIMITED) usage = t.usageGrows(used);
  else if (total > 0 && total < limit)
    usage = t.usageWhenFull(used, formatBytes((diskBytes / total) * limit));

  return (
    <div className="limit-setting">
      <div className="setting-row">
        <div>{t.limit}</div>
        <select
          aria-label={t.limit}
          value={customText === null ? (unconfirmed ?? limit) : "custom"}
          disabled={busy}
          onChange={(event) => {
            setUnconfirmed(null);
            if (event.target.value === "custom") {
              setCustom(String(limit || 5000));
            } else {
              setCustom(null);
              choose(Number(event.target.value));
            }
          }}
        >
          {PRESETS.map((preset) => (
            <option key={preset} value={preset}>
              {preset.toLocaleString()}
            </option>
          ))}
          <option value="custom">{t.limitCustom}</option>
          <option value={UNLIMITED}>{t.limitNever}</option>
        </select>
      </div>
      {customText !== null && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (customValid) choose(customValue);
          }}
        >
          <input
            type="number"
            aria-label={t.limitCustomLabel}
            min={1}
            max={MAX_LIMIT}
            step={1}
            value={customText}
            onChange={(event) => {
              setUnconfirmed(null);
              setCustom(event.target.value);
            }}
          />
          <button
            className="button"
            disabled={busy || !customValid || customValue === limit}
          >
            {t.save}
          </button>
        </form>
      )}
      {unconfirmed !== null && (
        <div className="limit-confirm" role="alert">
          <span>{t.limitWarning(total - unconfirmed)}</span>
          <button
            className="button"
            onClick={() => {
              setUnconfirmed(null);
              setCustom(null);
            }}
          >
            {t.cancel}
          </button>
          <button
            className="button destructive"
            disabled={busy}
            onClick={() => apply(unconfirmed)}
          >
            {t.limitConfirm}
          </button>
        </div>
      )}
      <p className="footnote">
        {usage} {t.usageFreed}
      </p>
    </div>
  );
}
