import type { CSSProperties } from "react";
import { useQuery } from "@tanstack/react-query";
import { Input, Select } from "antd";
import { api } from "../api/client";
import type { Classifier } from "../api/types";

interface Props {
  kind: string;
  value?: string;
  onChange?: (value?: string) => void;
  placeholder?: string;
  style?: CSSProperties;
  allowClear?: boolean;
  disabled?: boolean;
  /** Restrict selectable codes (e.g. historical decisions only 3/5/6). */
  allowedCodes?: string[];
  /** Show only the code, without the classifier name. */
  codeOnly?: boolean;
}

/**
 * Code field backed by a classifier. Falls back to a plain input when the
 * classifier is empty, so forms keep working before dictionaries are imported.
 */
export default function ClassifierSelect({
  kind,
  value,
  onChange,
  placeholder,
  style,
  allowClear = true,
  disabled,
  allowedCodes,
  codeOnly = false,
}: Props) {
  const { data = [], isLoading } = useQuery<Classifier[]>({
    queryKey: ["classifiers", kind],
    queryFn: () => api("list_classifiers", { kind }),
    staleTime: 60_000,
  });

  let items = data.filter((c) => c.isActive !== false);
  if (allowedCodes) items = items.filter((c) => allowedCodes.includes(c.code));

  if (isLoading) {
    return <Input value={value} onChange={(e) => onChange?.(e.target.value || undefined)} style={style} disabled={disabled} placeholder="Загрузка справочника…" />;
  }
  if (items.length === 0) {
    return (
      <Input
        value={value}
        onChange={(e) => onChange?.(e.target.value || undefined)}
        style={style}
        disabled={disabled}
        placeholder={placeholder ?? `Справочник «${kind}» пуст — введите код`}
      />
    );
  }

  const options = items.map((c) => ({
    value: c.code,
    label: codeOnly || !c.name || c.name === c.code ? c.code : `${c.code} — ${c.name}`,
  }));
  if (value && !options.some((o) => o.value === value)) {
    options.push({ value, label: `${value} (нет в справочнике)` });
  }
  return (
    <Select
      value={value}
      onChange={(v) => onChange?.(v)}
      options={options}
      showSearch
      allowClear={allowClear}
      optionFilterProp="label"
      style={style}
      disabled={disabled}
      placeholder={placeholder ?? "Выберите из справочника"}
    />
  );
}
