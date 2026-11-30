import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Alert, Button, Form, Input, Modal, Select, Space, Switch, Table, Tag, Popconfirm, message,
} from "antd";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, errMsg } from "../../api/client";
import ClassifierSelect from "../../components/ClassifierSelect";
import type { AppInfo, Organization } from "../../api/types";

interface HistBatch {
  id: string; createdAt: string; factsFile?: string; registryFile?: string; statsFile?: string;
  status: string; rowCount: number; needsData: number; ready: number; exported: number;
}
interface HistRow {
  id: string; batchId: string; groupKey: string; seq: number; source?: string;
  snils?: string; lastName?: string; firstName?: string; middleName?: string; birthDate?: string;
  lmszCode?: string; lmszName?: string;
  localMeasureUuid?: string; localMeasureCode?: string; localCategoryUuid?: string; localCategoryCode?: string;
  kmszCode?: string; onmszCode?: string; organizationId?: string;
  formCode?: string; periodicityCode?: string; financingCode?: string; basisCode?: string; unitCode?: string;
  decisionNumber?: string; decisionDate?: string; docTypeCode: string; actionTypeCode: string;
  externalMeasureId?: string; periods: any[]; related: any[]; extra: Record<string, string>;
  amountEquiv?: string; status: string; missing: string[]; errorText?: string;
}

const STATUS_COLOR: Record<string, string> = { needs_data: "orange", ready: "green", exported: "blue", error: "red" };
const STATUS_LABEL: Record<string, string> = { needs_data: "требует данных", ready: "готова", exported: "выгружена", error: "ошибка" };

export default function HistoricalImportPage({ info }: { info: AppInfo }) {
  const qc = useQueryClient();
  const central = info.nodeRole === "central";
  const { data: batches = [] } = useQuery<HistBatch[]>({ queryKey: ["hist_batches"], queryFn: () => api("hist_batches") });
  const { data: orgs = [] } = useQuery<Organization[]>({ queryKey: ["orgs"], queryFn: () => api("list_organizations") });
  const [batchId, setBatchId] = useState<string>();
  const batch = batches.find((b) => b.id === batchId);
  useEffect(() => {
    if (batches.length === 0) {
      if (batchId) setBatchId(undefined);
      return;
    }
    if (!batchId || !batches.some((b) => b.id === batchId)) {
      setBatchId(batches[0].id);
    }
  }, [batches, batchId]);

  const [filter, setFilter] = useState<string>("all");
  const { data: rows = [], isFetching } = useQuery<HistRow[]>({
    queryKey: ["hist_rows", batchId, filter],
    queryFn: () => api("hist_rows", { batchId, filter: { status: filter === "all" ? null : filter, limit: 5000 } }),
    enabled: !!batchId,
  });

  const refresh = () => {
    qc.invalidateQueries({ queryKey: ["hist_batches"] });
    qc.invalidateQueries({ queryKey: ["hist_rows", batchId] });
  };
  const deleteBatch = async () => {
    if (!batchId) return;
    try {
      await api("hist_delete_batch", { batchId });
      // Fetch the fresh list explicitly: the effect must not re-select the
      // deleted batch from a stale cache.
      const fresh = await api<HistBatch[]>("hist_batches");
      qc.setQueryData(["hist_batches"], fresh);
      qc.removeQueries({ queryKey: ["hist_rows"] });
      setExportResult(null);
      setBatchId(fresh.length > 0 ? fresh[0].id : undefined);
      message.success("Пакет удалён (CSV-файлы на диске остались)");
    } catch (e) { message.error(errMsg(e)); }
  };
  const createBatch = async () => {
    try { const b = await api<HistBatch>("hist_create_batch"); setBatchId(b.id); refresh(); }
    catch (e) { message.error(errMsg(e)); }
  };
  const importKind = async (kind: string) => {
    if (!batchId) { message.warning("Сначала создайте пакет"); return; }
    const p = await open({ multiple: false, filters: [{ name: "CSV/Excel", extensions: ["csv", "xlsx", "xls", "ods"] }] });
    if (typeof p !== "string") return;
    try {
      const r = await api<any>("hist_import_file", { batchId, kind, path: p });
      message.success(`Импортировано: ${r.imported}, пропущено: ${r.skipped}, с ФИО: ${r.withFio ?? 0}`);
      refresh();
    } catch (e) { message.error(errMsg(e)); }
  };
  const enrich = async () => {
    if (!batchId) return;
    try {
      const r = await api<any>("hist_enrich", {
        batchId,
        options: { group: true, generateNumbers: true, includeTerminations: true, numberPattern: null },
      });
      message.success(`Строк: ${r.rows}, отфильтровано до 2023: ${r.filtered ?? 0}, с ФИО: ${r.withFio ?? 0}; назначений: ${r.assignments}, прекращений: ${r.terminations}; готово: ${r.ready}, требуют данных: ${r.needsData}`);
      if (r.messages?.length) message.warning(r.messages.slice(0, 5).join("; "));
      refresh();
    } catch (e) { message.error(errMsg(e)); }
  };
  const exportHist = async () => {
    if (!batchId) return;
    try {
      const r = await api<any>("hist_export", { batchId, outDir: null });
      setExportResult(r);
      message.success(`Выгружено решений: ${r.decisionCount}, файлов: ${r.packageCount}`);
      refresh();
    } catch (e) { message.error(errMsg(e)); refresh(); }
  };

  const [editRow, setEditRow] = useState<HistRow | null>(null);
  const [form] = Form.useForm();
  const openEdit = (r: HistRow) => {
    setEditRow(r);
    form.setFieldsValue({
      ...r,
      reasonCode: r.extra?.["Решение_СведенияОПриостПрекращ_ПричинаПрекращПриост"],
      periods: r.periods ?? [],
      related: r.related ?? [],
    });
  };
  const saveRow = async () => {
    if (!editRow) return;
    try {
      const v = await form.validateFields();
      await api("hist_update_row", {
        input: {
          id: editRow.id,
          ...v,
          periods: (v.periods ?? []).map((p: any) => ({ v: 1, ...p })),
          related: (v.related ?? []).map((p: any) => ({ v: 1, ...p })),
          reasonCode: v.reasonCode ?? null,
        },
      });
      message.success("Сохранено");
      setEditRow(null);
      refresh();
    } catch (e) { message.error(errMsg(e)); }
  };

  const [bulkOpen, setBulkOpen] = useState(false);
  const [bulkForm] = Form.useForm();
  const saveBulk = async () => {
    if (!batchId) return;
    try {
      const v = await bulkForm.validateFields();
      const n = await api<number>("hist_bulk_fill", {
        batchId,
        patch: { ...v, onlyMissing: !!v.onlyMissing },
      });
      message.success(`Обновлено строк: ${n}`);
      setBulkOpen(false);
      refresh();
    } catch (e) { message.error(errMsg(e)); }
  };

  const [exportResult, setExportResult] = useState<any>(null);
  const orgName = (id?: string) => orgs.find((o) => o.id === id)?.name ?? "—";

  return (
    <Space direction="vertical" style={{ width: "100%" }} size="middle">
      {!central && <Alert type="error" showIcon message="Исторический импорт доступен только на центральном узле." />}
      <Alert
        type="warning" showIcon
        message="Исторический импорт — отдельный контур. Он не создаёт обычные решения/факты и не смешивается с текущими мерами."
        description="Порядок: загрузите реестр ЛМСЗ и выгрузки → автогенерация → заполните недостающие поля → экспортируйте исторические решения CSV (не более 10 000 записей в пакете). Записи с датой начала до 01.01.2023 отбрасываются; дубли (СНИЛС+мера+период+сумма) объединяются; ФИО подтягивается из отчётов, поля ЛМСЗ — из реестра. Факты за 2023–30.11.2026 по методичке не требуются: исторические данные идут решениями. Отчёты статистики по каждой ЛМСЗ загружайте отдельными файлами — они добавляются, а не затирают друг друга."
      />

      <Space wrap>
        <Select
          style={{ width: 420 }} placeholder="Пакет импорта" value={batchId} onChange={setBatchId}
          options={batches.map((b) => ({ value: b.id, label: `${b.id.slice(0, 8)} — ${b.status} (${b.rowCount})` }))}
        />
        <Button disabled={!central} onClick={createBatch}>Новый пакет</Button>
        <Button disabled={!central || !batchId} onClick={() => importKind("registry")}>Реестр ЛМСЗ</Button>
        <Button disabled={!central || !batchId} onClick={() => importKind("facts")}>Выгрузка фактов</Button>
        <Button disabled={!central || !batchId} onClick={() => importKind("stats")}>Отчёты статистики</Button>
        <Button type="primary" disabled={!central || !batchId} onClick={enrich}>Автогенерация</Button>
        <Button disabled={!central || !batchId} onClick={() => { bulkForm.resetFields(); setBulkOpen(true); }}>Массово заполнить</Button>
        <Button type="primary" disabled={!central || !batchId} danger onClick={exportHist}>Экспорт исторических решений</Button>
        <Popconfirm title="Удалить пакет и все его строки? CSV-файлы на диске останутся." onConfirm={deleteBatch} disabled={!central || !batchId}>
          <Button danger disabled={!central || !batchId}>Удалить пакет</Button>
        </Popconfirm>
      </Space>

      {batch && (
        <Space wrap>
          <Tag>строк: {batch.rowCount}</Tag>
          <Tag color="orange">требуют данных: {batch.needsData}</Tag>
          <Tag color="green">готовы: {batch.ready}</Tag>
          <Tag color="blue">выгружено: {batch.exported}</Tag>
          <span>Реестр: {batch.registryFile ? "загружен" : "нет"}</span>
          <span>Факты: {batch.factsFile ? "загружены" : "нет"}</span>
          <span>Статистика: {batch.statsFile ? "загружена" : "нет"}</span>
        </Space>
      )}

      {exportResult && (
        <Alert
          type="success" showIcon
          message={`Экспорт: ${exportResult.decisionCount} решений в ${exportResult.packageCount} файлах`}
          description={exportResult.files.map((f: any) => (
            <div key={f.path}><a onClick={() => openPath(f.path)}>{f.path}</a> — {f.decisionCount}</div>
          ))}
        />
      )}

      <Space>
        <span>Фильтр:</span>
        <Select style={{ width: 200 }} value={filter} onChange={setFilter} options={[
          { value: "all", label: "Все" },
          { value: "needs_data", label: "Требуют данных" },
          { value: "ready", label: "Готовы" },
          { value: "exported", label: "Выгружены" },
        ]} />
      </Space>

      <Table
        rowKey="id" size="small" loading={isFetching} dataSource={rows}
        pagination={{ pageSize: 50 }}
        columns={[
          { title: "#", dataIndex: "seq", width: 60 },
          { title: "Тип", dataIndex: "docTypeCode", width: 60, render: (v: string) => <Tag>{v}</Tag> },
          { title: "СНИЛС", dataIndex: "snils", width: 130 },
          { title: "ФИО", render: (_: any, r: HistRow) => `${r.lastName ?? ""} ${r.firstName ?? ""} ${r.middleName ?? ""}` },
          { title: "ЛМСЗ", render: (_: any, r: HistRow) => r.lmszCode ?? r.lmszName ?? "—" },
          { title: "Период", width: 210, render: (_: any, r: HistRow) => r.periods[0] ? `${r.periods[0].dateFrom} — ${r.periods[0].dateTo ?? ""}` : (r.docTypeCode === "5" ? "прекращение" : "—") },
          { title: "Сумма", width: 100, render: (_: any, r: HistRow) => r.periods[0]?.amount ?? "—" },
          { title: "Номер", dataIndex: "decisionNumber", width: 180 },
          { title: "Статус", dataIndex: "status", width: 130, render: (v: string) => <Tag color={STATUS_COLOR[v]}>{STATUS_LABEL[v] ?? v}</Tag> },
          { title: "Не хватает", dataIndex: "missing", ellipsis: true, render: (m: string[]) => (m?.length ? m.join(", ") : "") },
          { title: "Действия", width: 120, render: (_: any, r: HistRow) => (<Button size="small" onClick={() => openEdit(r)}>Заполнить</Button>) },
        ]}
      />

      <Modal width={880} open={!!editRow} title={`Строка ${editRow?.docTypeCode === "5" ? "о прекращении" : "о назначении"}`}
        onOk={saveRow} onCancel={() => setEditRow(null)} okText="Сохранить" cancelText="Отмена">
        <Form form={form} layout="vertical">
          <Space size="large" wrap>
            <Form.Item name="lastName" label="Фамилия"><Input style={{ width: 180 }} /></Form.Item>
            <Form.Item name="firstName" label="Имя"><Input style={{ width: 150 }} /></Form.Item>
            <Form.Item name="middleName" label="Отчество"><Input style={{ width: 180 }} /></Form.Item>
            <Form.Item name="birthDate" label="Дата рождения (ГГГГ-ММ-ДД)"><Input style={{ width: 170 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="organizationId" label="ОНМСЗ"><Select style={{ width: 280 }} options={orgs.map((o) => ({ value: o.id, label: o.name }))} /></Form.Item>
            <Form.Item name="decisionNumber" label="Номер решения"><Input style={{ width: 200 }} /></Form.Item>
            <Form.Item name="decisionDate" label="Дата решения"><Input style={{ width: 130 }} placeholder="ГГГГ-ММ-ДД" /></Form.Item>
            <Form.Item name="docTypeCode" label="Тип документа"><ClassifierSelect kind="doc_type" allowedCodes={["3", "5", "6"]} style={{ width: 240 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="kmszCode" label="КодМСЗ (КМСЗ)"><Input style={{ width: 130 }} /></Form.Item>
            <Form.Item name="localMeasureUuid" label="КодЛМСЗ (UUID)"><Input style={{ width: 300 }} /></Form.Item>
            <Form.Item name="localMeasureCode" label="ЛМСЗ"><Input style={{ width: 160 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="localCategoryUuid" label="Код локальной категории (UUID)"><Input style={{ width: 300 }} /></Form.Item>
            <Form.Item name="localCategoryCode" label="Локальная категория"><Input style={{ width: 200 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="formCode" label="Форма"><ClassifierSelect kind="form" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="periodicityCode" label="Периодичность"><ClassifierSelect kind="periodicity" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="financingCode" label="Финансирование"><ClassifierSelect kind="financing" style={{ width: 240 }} /></Form.Item>
            <Form.Item name="basisCode" label="Основание"><ClassifierSelect kind="basis" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="unitCode" label="ОКЕИ"><ClassifierSelect kind="okei" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="externalMeasureId" label="UUID меры (для ЭС)"><Input style={{ width: 280 }} /></Form.Item>
          </Space>
          <Form.Item name="reasonCode" label="Причина прекращения/приостановления"><ClassifierSelect kind="reason_status" style={{ width: 300 }} /></Form.Item>
          {editRow?.docTypeCode === "3" && (
            <Form.List name="periods">
              {(fields, { add, remove }) => (
                <div>
                  <b>Периоды назначения</b>
                  {fields.map((f) => (
                    <Space key={f.key} size="small" wrap style={{ display: "flex", marginTop: 8 }} align="baseline">
                      <Form.Item name={[f.name, "dateFrom"]} noStyle><Input placeholder="Дата с" style={{ width: 130 }} /></Form.Item>
                      <Form.Item name={[f.name, "dateTo"]} noStyle><Input placeholder="Дата по" style={{ width: 130 }} /></Form.Item>
                      <Form.Item name={[f.name, "amount"]} noStyle><Input placeholder="Сумма" style={{ width: 100 }} /></Form.Item>
                      <Form.Item name={[f.name, "unitCode"]} noStyle><ClassifierSelect kind="okei" style={{ width: 180 }} /></Form.Item>
                      <Form.Item name={[f.name, "monetaryEquivalent"]} noStyle><Input placeholder="Эквивалент" style={{ width: 120 }} /></Form.Item>
                      <Button size="small" danger onClick={() => remove(f.name)}>×</Button>
                    </Space>
                  ))}
                  <Button size="small" style={{ marginTop: 8 }} onClick={() => add({ unitCode: editRow?.unitCode ?? "383" })}>+ период</Button>
                </div>
              )}
            </Form.List>
          )}
          <Form.List name="related">
            {(fields, { add, remove }) => (
              <div style={{ marginTop: 12 }}>
                <b>Связанное лицо (лицо-основание)</b>
                {fields.map((f) => (
                  <Space key={f.key} size="small" wrap style={{ display: "flex", marginTop: 8 }} align="baseline">
                    <Form.Item name={[f.name, "snils"]} noStyle><Input placeholder="СНИЛС" style={{ width: 130 }} /></Form.Item>
                    <Form.Item name={[f.name, "lastName"]} noStyle><Input placeholder="Фамилия" style={{ width: 130 }} /></Form.Item>
                    <Form.Item name={[f.name, "firstName"]} noStyle><Input placeholder="Имя" style={{ width: 110 }} /></Form.Item>
                    <Form.Item name={[f.name, "middleName"]} noStyle><Input placeholder="Отчество" style={{ width: 130 }} /></Form.Item>
                    <Form.Item name={[f.name, "birthDate"]} noStyle><Input placeholder="ДР ГГГГ-ММ-ДД" style={{ width: 130 }} /></Form.Item>
                    <Button size="small" danger onClick={() => remove(f.name)}>×</Button>
                  </Space>
                ))}
                <Button size="small" style={{ marginTop: 8 }} onClick={() => add({ v: 1 })}>+ связанное лицо</Button>
              </div>
            )}
          </Form.List>
          <div style={{ marginTop: 12 }}>
            <b>Не хватает:</b> {editRow?.missing?.length ? editRow.missing.join(", ") : "—"}
            {editRow?.errorText && <div style={{ color: "#c00" }}>{editRow.errorText}</div>}
          </div>
        </Form>
      </Modal>

      <Modal width={760} open={bulkOpen} title="Массовое заполнение" onOk={saveBulk} onCancel={() => setBulkOpen(false)} okText="Применить" cancelText="Отмена">
        <Form form={bulkForm} layout="vertical">
          <Form.Item name="onlyMissing" label="Только пустые поля" valuePropName="checked"><Switch /></Form.Item>
          <Space size="large" wrap>
            <Form.Item name="organizationId" label="ОНМСЗ"><Select style={{ width: 280 }} options={orgs.map((o) => ({ value: o.id, label: o.name }))} /></Form.Item>
            <Form.Item name="kmszCode" label="КодМСЗ"><Input style={{ width: 120 }} /></Form.Item>
            <Form.Item name="unitCode" label="ОКЕИ"><ClassifierSelect kind="okei" style={{ width: 200 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="localMeasureUuid" label="КодЛМСЗ (UUID)"><Input style={{ width: 300 }} /></Form.Item>
            <Form.Item name="localMeasureCode" label="ЛМСЗ"><Input style={{ width: 150 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="localCategoryUuid" label="Код категории (UUID)"><Input style={{ width: 300 }} /></Form.Item>
            <Form.Item name="localCategoryCode" label="Категория"><Input style={{ width: 180 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="formCode" label="Форма"><ClassifierSelect kind="form" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="periodicityCode" label="Периодичность"><ClassifierSelect kind="periodicity" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="financingCode" label="Финансирование"><ClassifierSelect kind="financing" style={{ width: 240 }} /></Form.Item>
            <Form.Item name="basisCode" label="Основание"><ClassifierSelect kind="basis" style={{ width: 200 }} /></Form.Item>
          </Space>
          <Form.Item name="numberPattern" label="Шаблон номера (если нужно перегенерировать)">
            <Input placeholder="HIST-{org_code}-{seq:6}" />
          </Form.Item>
        </Form>
      </Modal>
    </Space>
  );
}
