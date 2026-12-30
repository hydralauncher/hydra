import { useTranslation } from "react-i18next";
import { useStatsSection } from "../widgets/slot-game/stats-section";
import { isRecord } from "../widgets/slot-game/slot-section";
import {
  readVehicle,
  readWeapons,
  str,
} from "../widgets/cyberpunk/cyberpunk-data";
import { SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./cyberpunk-settings.scss";

function usePickerData({ widgetId, settings, type }: WidgetSettingsProps) {
  const { section } = useStatsSection(widgetId, settings, type, true);
  const data: unknown = section?.data;
  return isRecord(data) ? data : null;
}

function Picker({
  label,
  value,
  options,
  onPick,
}: Readonly<{
  label: string;
  value: string;
  options: { value: string; label: string }[];
  onPick: (value: string) => void;
}>) {
  return (
    <SettingField label={label}>
      <select
        className="cyberpunk-picker"
        aria-label={label}
        value={value}
        onChange={(event) => onPick(event.target.value)}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </SettingField>
  );
}

export function CyberpunkWeaponSettings(props: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const weapons = readWeapons(usePickerData(props)?.weapons);
  if (weapons.length === 0) return null;
  const chosen = str(props.settings.weapon);
  return (
    <Picker
      label={t("widget_cyberpunk_favorite_weapon")}
      value={
        weapons.find((weapon) => weapon.id === chosen)?.id ?? weapons[0].id
      }
      options={weapons.map((weapon) => ({
        value: weapon.id,
        label: weapon.name,
      }))}
      onPick={(weapon) => props.onChange({ weapon })}
    />
  );
}

export function CyberpunkGarageSettings(props: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const found = usePickerData(props)?.vehicles;
  const vehicles = Array.isArray(found)
    ? found.flatMap((record) => {
        const id = str(record);
        return id ? [readVehicle(id)] : [];
      })
    : [];
  if (vehicles.length === 0) return null;
  const chosen = str(props.settings.vehicle);
  return (
    <Picker
      label={t("widget_cyberpunk_main_ride")}
      value={
        vehicles.find((vehicle) => vehicle.id === chosen)?.id ?? vehicles[0].id
      }
      options={vehicles.map((vehicle) => ({
        value: vehicle.id,
        label: `${vehicle.make} ${vehicle.name}`,
      }))}
      onPick={(vehicle) => props.onChange({ vehicle })}
    />
  );
}
