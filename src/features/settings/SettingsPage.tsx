import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Card, Descriptions, Button, Space, Input, Select, message, Table, Typography } from "antd";
import { api, errMsg } from "../../api/client";
import type { AppInfo } from "../../api/types";

export default function SettingsPage({ info }: { info: AppInfo }) {
  const qc = useQueryClient();
  const { data = {} } = useQuery<Record<string, string>>({ queryKey: ["settings"], queryFn: () => api("get_settings") });
  const [editKey, setEditKey] = useState<string>();
  const [editVal, setEditVal] = useState("");

  const save = async (k: string, v: string) => {
    try { await api("set_setting", { key: k, value: v }); message.success("Сохранено"); qc.invalidateQueries({ queryKey: ["settings"] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const backup = async () => { try { const p = await api("backup_now"); message.success("Резервная копия: " + p); } catch (e) { message.error(errMsg(e)); } };
  const openDataDir = async (sub: string) => {
    try {
      await api("open_data_folder", { sub });
    } catch (e) {
      message.error(errMsg(e));
    }
  };

  const rows = Object.entries(data).filter(([k]) => k !== "passphrase_verifier").sort(([a], [b]) => a.localeCompare(b)).map(([k, v]) => ({ key: k, value: v }));

  const EDIT_OPTIONS: Record<string, { value: string; label: string }[]> = {
    csv_separator: [{ value: ",", label: "Запятая ," }, { value: ";", label: "Точка с запятой ;" }],
    csv_date_format: [{ value: "dd.MM.yyyy", label: "dd.MM.yyyy" }, { value: "yyyy-MM-dd", label: "yyyy-MM-dd" }],
    allow_export_with_warnings: [{ value: "true", label: "Да" }, { value: "false", label: "Нет" }],
  };

  return (
    <Space direction="vertical" style={{ width: "100%" }} size="large">
      <Card title="Сведения об узле">
        <Descriptions column={1} bordered size="small">
          <Descriptions.Item label="Идентификатор узла">{info.nodeId}</Descriptions.Item>
          <Descriptions.Item label="Роль">{info.nodeRole === "central" ? "Центральный узел" : "Satellite"}</Descriptions.Item>
          <Descriptions.Item label="Каталог данных">{info.dataDir}</Descriptions.Item>
          <Descriptions.Item label="Файл БД">{info.dbPath}</Descriptions.Item>
          <Descriptions.Item label="Версия схемы">{info.schemaVersion}</Descriptions.Item>
          <Descriptions.Item label="Версия программы">{info.appVersion}</Descriptions.Item>
        </Descriptions>
        <Space style={{ marginTop: 12 }}>
          <Button onClick={backup}>Создать резервную копию</Button>
          <Button onClick={() => openDataDir("backups")}>Открыть папку копий</Button>
          <Button onClick={() => openDataDir("logs")}>Открыть журнал</Button>
          <Button onClick={() => openDataDir("exports")}>Открыть папку выгрузок</Button>
        </Space>
      </Card>
      <Card title="Параметры">
        <Typography.Paragraph type="secondary">csv_separator — «,» по умолчанию, «;» для варианта официального шаблона. csv_date_format — dd.MM.yyyy или yyyy-MM-dd.</Typography.Paragraph>
        <Table rowKey="key" size="small" pagination={false} dataSource={rows} columns={[
          { title: "Ключ", dataIndex: "key", width: 260 },
          { title: "Значение", dataIndex: "value", render: (_: any, r: any) => editKey === r.key
            ? <Space>
                {EDIT_OPTIONS[r.key]
                  ? <Select value={editVal} onChange={setEditVal} options={EDIT_OPTIONS[r.key]} style={{ width: 260 }} />
                  : <Input value={editVal} onChange={(e) => setEditVal(e.target.value)} style={{ width: 260 }} />}
                <Button size="small" type="primary" onClick={() => { save(r.key, editVal); setEditKey(undefined); }}>OK</Button>
              </Space>
            : <Space><span>{r.value}</span><Button size="small" onClick={() => { setEditKey(r.key); setEditVal(r.value); }}>Изменить</Button></Space> },
        ]} />
      </Card>
    </Space>
  );
}
