import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Table, Button, Space, message, Tag, Modal, Select, Alert, List } from "antd";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, errMsg } from "../../api/client";
import type { AppInfo, ExportBatch, ExportItem } from "../../api/types";

const STATUS_COLOR: Record<string, string> = { generated: "blue", uploaded: "orange", partially_accepted: "gold", accepted: "green", failed: "red" };
const STATUS_LABEL: Record<string, string> = { generated: "сформирован", uploaded: "загружен", partially_accepted: "частично принят", accepted: "принят", failed: "неуспешен" };
const ITEM_COLOR: Record<string, string> = { pending: "default", accepted: "green", rejected: "red" };

export default function ExportsPage({ info }: { info: AppInfo }) {
  const qc = useQueryClient();
  const { data = [], isFetching } = useQuery<ExportBatch[]>({ queryKey: ["batches"], queryFn: () => api("batches_list") });
  const [detail, setDetail] = useState<ExportBatch | null>(null);
  const [items, setItems] = useState<ExportItem[]>([]);
  const [protoOpen, setProtoOpen] = useState(false);
  const [protoPath, setProtoPath] = useState<string>();
  const [mode, setMode] = useState("auto");
  const [preview, setPreview] = useState<any>(null);
  const [result, setResult] = useState<any>(null);

  const refresh = () => qc.invalidateQueries({ queryKey: ["batches"] });
  const showDetail = async (b: ExportBatch) => { setDetail(b); setItems(await api("batch_items", { id: b.id })); };
  const act = async (fn: string, args: any, ok: string) => { try { await api(fn, args); message.success(ok); refresh(); if (detail) showDetail(detail); } catch (e) { message.error(errMsg(e)); } };
  const retry = async (b: ExportBatch) => { try { const nb = await api("batch_retry_rejected", { id: b.id, outDir: null }); message.success(`Создан новый пакет для отклонённых: ${nb.id}`); refresh(); } catch (e) { message.error(errMsg(e)); } };
  const pickProto = async () => {
    const p = await open({ multiple: false, filters: [{ name: "Протоколы", extensions: ["xlsx", "xls", "ods", "csv"] }] });
    if (typeof p === "string" && detail) { setProtoPath(p); setPreview(null); try { setPreview(await api("protocol_preview", { batchId: detail.id, path: p, mode })); } catch (e) { message.error(errMsg(e)); } }
  };
  const applyProto = async () => {
    if (!detail || !protoPath) return;
    try { const r = await api("protocol_apply", { batchId: detail.id, path: protoPath, mode }); setResult(r); refresh(); showDetail(detail); }
    catch (e) { message.error(errMsg(e)); }
  };

  return (
    <div>
      <Table rowKey="id" size="small" loading={isFetching} dataSource={data} pagination={{ pageSize: 20 }} columns={[
        { title: "Пакет", dataIndex: "id", width: 300, render: (v: string) => <a onClick={() => { const b = data.find((x) => x.id === v); if (b) showDetail(b); }}>{v}</a> },
        { title: "Тип", dataIndex: "kind", width: 110, render: (v: string) => v === "decisions" ? "решения" : "факты" },
        { title: "Строк", dataIndex: "rowCount", width: 80 },
        { title: "Статус", dataIndex: "workflowStatus", width: 150, render: (v: string) => <Tag color={STATUS_COLOR[v]}>{STATUS_LABEL[v] ?? v}</Tag> },
        { title: "Создан", dataIndex: "createdAt", width: 190 },
        { title: "Действия", width: 420, render: (_: any, b: ExportBatch) => (
          <Space size={4}>
            <Button size="small" onClick={() => openPath(b.filePath)}>CSV</Button>
            <Button size="small" onClick={() => { setDetail(b); setProtoOpen(true); setPreview(null); setResult(null); setProtoPath(undefined); }} disabled={info.nodeRole !== "central"}>Протокол</Button>
            <Button size="small" disabled={info.nodeRole !== "central" || b.workflowStatus !== "generated"} onClick={() => act("batch_mark_uploaded", { id: b.id }, "Отмечено загруженным")}>Загружен</Button>
            <Button size="small" disabled={info.nodeRole !== "central"} onClick={() => act("batch_mark_accepted_all", { id: b.id }, "Все записи приняты")}>Принять все</Button>
            <Button size="small" danger disabled={info.nodeRole !== "central"} onClick={() => act("batch_mark_failed", { id: b.id }, "Помечено неуспешным")}>Неуспех</Button>
          </Space>
        ) },
      ]} />
      <Modal width={1000} open={!!detail && !protoOpen} title={`Пакет ${detail?.id ?? ""}`} onCancel={() => setDetail(null)} footer={<Space><Button onClick={() => detail && retry(detail)} disabled={info.nodeRole !== "central"}>Повторить отклонённые</Button><Button onClick={() => setDetail(null)}>Закрыть</Button></Space>}>
        <p>Файл: {detail?.filePath}</p>
        <p>SHA-256: {detail?.fileSha256}</p>
        <Table rowKey="id" size="small" dataSource={items} pagination={{ pageSize: 12 }} columns={[
          { title: "Тип", dataIndex: "entityType", width: 100 },
          { title: "GUID записи", dataIndex: "recordGuid", width: 300 },
          { title: "Статус", dataIndex: "itemStatus", width: 110, render: (v: string) => <Tag color={ITEM_COLOR[v]}>{v}</Tag> },
          { title: "ИД ЕЦП", dataIndex: "ecpId", width: 160 },
          { title: "Ошибка", dataIndex: "errorText" },
        ]} />
      </Modal>
      <Modal width={900} open={protoOpen} title="Импорт протокола загрузки" onCancel={() => setProtoOpen(false)}
        footer={<Space><Button onClick={pickProto}>Выбрать файл</Button><Button type="primary" onClick={applyProto} disabled={!protoPath}>Применить</Button><Button onClick={() => setProtoOpen(false)}>Закрыть</Button></Space>}>
        <Space direction="vertical" style={{ width: "100%" }}>
          <Space><span>Режим:</span>
            <Select value={mode} onChange={setMode} style={{ width: 220 }} options={[
              { value: "auto", label: "Авто" }, { value: "per_row", label: "Построчно по статусу" },
              { value: "errors_only", label: "Только ошибки" }, { value: "all_accepted", label: "Все приняты" }]} />
          </Space>
          <Alert type="info" showIcon message="Сопоставление по GUID записи, иначе по номеру решения + СНИЛС. Несопоставленные строки попадут в отчёт и не применяются." />
          {preview && <Alert type="warning" showIcon message={`Режим: ${preview.modeUsed}; строк: ${preview.rows.length}; сопоставлено: ${preview.matched}; не сопоставлено: ${preview.unmatched}; записей в пакете: ${preview.batchItems}`} />}
          {result && <Alert type="success" showIcon message={`Принято: ${result.accepted}, отклонено: ${result.rejected}, в ожидании: ${result.pending}; статус пакета: ${result.batchStatus}`} description={result.messages?.length ? result.messages.join("; ") : undefined} />}
        </Space>
      </Modal>
    </div>
  );
}
