import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Card, Input, Button, Space, Alert, Select, message, Descriptions, Divider, Typography } from "antd";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, errMsg } from "../../api/client";
import type { AppInfo, Organization } from "../../api/types";

export default function SyncPage({ info }: { info: AppInfo }) {
  const { data: orgs = [] } = useQuery<Organization[]>({ queryKey: ["orgs"], queryFn: () => api("list_organizations") });
  const [pass, setPass] = useState("");
  const [scope, setScope] = useState<string[]>([]);
  const [expResult, setExpResult] = useState<any>(null);
  const [importPath, setImportPath] = useState<string>();
  const [impPass, setImpPass] = useState("");
  const [preview, setPreview] = useState<any>(null);
  const [impResult, setImpResult] = useState<any>(null);

  const doExport = async () => {
    try {
      const dir = await open({ directory: true, multiple: false });
      const r = await api("sync_export", { outDir: typeof dir === "string" ? dir : null, passphrase: pass, scopeOrgIds: scope });
      setExpResult(r); message.success("Пакет синхронизации создан");
    } catch (e) { message.error(errMsg(e)); }
  };
  const pickImport = async () => {
    const p = await open({ multiple: false, filters: [{ name: "Пакет синхронизации", extensions: ["msp-sync"] }] });
    if (typeof p === "string") { setImportPath(p); setPreview(null); setImpResult(null); }
  };
  const doPreview = async () => {
    if (!importPath) return;
    try { setPreview(await api("sync_preview", { path: importPath, passphrase: impPass })); }
    catch (e) { message.error(errMsg(e)); }
  };
  const doApply = async () => {
    if (!importPath) return;
    try { const r = await api("sync_apply", { path: importPath, passphrase: impPass }); setImpResult(r); message.success("Пакет применён"); }
    catch (e) { message.error(errMsg(e)); }
  };

  return (
    <Space direction="vertical" style={{ width: "100%" }} size="large">
      <Card title="Экспорт пакета синхронизации">
        <Space direction="vertical" style={{ width: "100%" }}>
          <Alert type="info" showIcon message="Пакет шифруется парольной фразой (age) и сжимается gzip. Передаётся вручную (файл .msp-sync)." />
          <Input.Password placeholder="Парольная фраза обмена" value={pass} onChange={(e) => setPass(e.target.value)} style={{ maxWidth: 360 }} />
          <Select mode="multiple" placeholder="ОНМСЗ в scope (пусто = все)" style={{ width: "100%", maxWidth: 600 }} value={scope} onChange={setScope} options={orgs.map((o) => ({ value: o.id, label: o.name }))} />
          <Button type="primary" onClick={doExport}>Экспортировать пакет</Button>
          {expResult && (
            <Descriptions column={1} size="small" bordered>
              <Descriptions.Item label="Файл">{expResult.path} <Button size="small" onClick={() => openPath(expResult.path)}>Открыть</Button></Descriptions.Item>
              <Descriptions.Item label="SHA-256">{expResult.sha256}</Descriptions.Item>
              <Descriptions.Item label="Записей">{Object.entries(expResult.counts).map(([k, v]) => `${k}: ${v}`).join(", ")}</Descriptions.Item>
            </Descriptions>
          )}
        </Space>
      </Card>
      <Card title="Импорт пакета синхронизации">
        <Space direction="vertical" style={{ width: "100%" }}>
          <Space><Button onClick={pickImport}>Выбрать файл</Button><Typography.Text>{importPath ?? "не выбран"}</Typography.Text></Space>
          <Input.Password placeholder="Парольная фраза обмена" value={impPass} onChange={(e) => setImpPass(e.target.value)} style={{ maxWidth: 360 }} />
          <Space><Button onClick={doPreview} disabled={!importPath}>Предпросмотр</Button><Button type="primary" onClick={doApply} disabled={!importPath}>Применить</Button></Space>
          {preview && <Alert type="warning" showIcon message={`Слияние: новых ${preview.new}, обновлено ${preview.updated}, без изменений ${preview.unchanged}, tombstone ${preview.tombstone}, конфликтов ${preview.conflicts.length}`} description={preview.conflicts.length ? preview.conflicts.join("; ") : undefined} />}
          {impResult && <Alert type="success" showIcon message={`Применено: новых ${impResult.new}, обновлено ${impResult.updated}, без изменений ${impResult.unchanged}`} />}
        </Space>
      </Card>
    </Space>
  );
}
