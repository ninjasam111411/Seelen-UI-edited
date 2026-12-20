import { Select, Switch } from "antd";
import { useEffect, useState } from "preact/hooks";
import { useTranslation } from "react-i18next";

import { ROOM_THEMES } from "../../../../../../svelte/console-room/room-map.ts";
import {
  SettingsGroup,
  SettingsOption,
} from "../../../../components/SettingsBox/index.tsx";

// The room keeps these in its own storage; all New UI windows share one origin, and each widget's
// keys are prefixed with its id, so settings reads and writes them directly. The room follows
// changes right away (storage event).
const PREFIX = "@seelen/console-room:";
const KEYS = {
  theme: "new-ui.room-theme",
  daily: "new-ui.room-daily",
  sound: "new-ui.room-sound",
  motion: "new-ui.room-motion",
  tvPlay: "new-ui.tv-play",
  tvGrow: "new-ui.tv-grow",
};

function nativeStorage(): Storage | null {
  try {
    const descriptor = Object.getOwnPropertyDescriptor(
      Window.prototype,
      "localStorage",
    );
    return (descriptor?.get?.call(window) as Storage) ?? null;
  } catch {
    return null;
  }
}

function read(key: string): string | null {
  return nativeStorage()?.getItem(PREFIX + key) ?? null;
}

function write(key: string, value: string) {
  nativeStorage()?.setItem(PREFIX + key, value);
}

export function ConsoleRoomSettings() {
  const { t } = useTranslation();
  const [theme, setTheme] = useState(read(KEYS.theme) ?? "room");
  const [daily, setDaily] = useState(read(KEYS.daily) === "1");
  const [sound, setSound] = useState(read(KEYS.sound) === "1");
  const [motion, setMotion] = useState(read(KEYS.motion) !== "0");
  const [tvPlay, setTvPlay] = useState(read(KEYS.tvPlay) !== "0");
  const [tvGrow, setTvGrow] = useState(read(KEYS.tvGrow) ?? "10");

  // keep in step when the room itself changes something
  useEffect(() => {
    const onStorage = () => {
      setTheme(read(KEYS.theme) ?? "room");
      setDaily(read(KEYS.daily) === "1");
      setSound(read(KEYS.sound) === "1");
      setMotion(read(KEYS.motion) !== "0");
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  return (
    <SettingsGroup>
      <SettingsOption
        label={t("room_settings.look")}
        description={t("room_settings.look_description")}
        action={
          <Select
            style={{ width: 200 }}
            value={theme}
            disabled={daily}
            onChange={(value: string) => {
              setTheme(value);
              write(KEYS.theme, value);
            }}
            options={ROOM_THEMES.map((look) => ({
              value: look.id,
              label: look.name,
            }))}
          />
        }
      />
      <SettingsOption
        label={t("room_settings.daily")}
        description={t("room_settings.daily_description")}
        action={
          <Switch
            checked={daily}
            onChange={(value) => {
              setDaily(value);
              write(KEYS.daily, value ? "1" : "0");
            }}
          />
        }
      />
      <SettingsOption
        label={t("room_settings.sound")}
        description={t("room_settings.sound_description")}
        action={
          <Switch
            checked={sound}
            onChange={(value) => {
              setSound(value);
              write(KEYS.sound, value ? "1" : "0");
            }}
          />
        }
      />
      <SettingsOption
        label={t("room_settings.tv_play")}
        description={t("room_settings.tv_play_description")}
        action={
          <Switch
            checked={tvPlay}
            onChange={(value) => {
              setTvPlay(value);
              write(KEYS.tvPlay, value ? "1" : "0");
            }}
          />
        }
      />
      <SettingsOption
        label={t("room_settings.tv_grow")}
        description={t("room_settings.tv_grow_description")}
        action={
          <Select
            style={{ width: 200 }}
            value={tvGrow}
            disabled={!tvPlay}
            onChange={(value: string) => {
              setTvGrow(value);
              write(KEYS.tvGrow, value);
            }}
            options={[
              { value: "3", label: t("room_settings.minutes", { 0: 3 }) },
              { value: "10", label: t("room_settings.minutes", { 0: 10 }) },
              { value: "20", label: t("room_settings.minutes", { 0: 20 }) },
              { value: "45", label: t("room_settings.minutes", { 0: 45 }) },
              { value: "0", label: t("room_settings.stay_on_tv") },
            ]}
          />
        }
      />
      <SettingsOption
        label={t("room_settings.motion")}
        description={t("room_settings.motion_description")}
        action={
          <Switch
            checked={motion}
            onChange={(value) => {
              setMotion(value);
              write(KEYS.motion, value ? "1" : "0");
            }}
          />
        }
      />
    </SettingsGroup>
  );
}
