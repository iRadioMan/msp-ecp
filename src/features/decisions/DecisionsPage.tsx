import { useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Table, Button, Space, Select, Input, Modal, Form, message, Tag, Popconfirm, Checkbox, Alert, List, Tooltip } from "antd";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errMsg } from "../../api/client";
import ClassifierSelect from "../../components/ClassifierSelect";
import type { AppInfo, Decision, Organization, Profile, Citizen, Issue } from "../../api/types";

const STATUS_COLOR: Record<string, string> = { draft: "default", ready: "blue", exported: "orange", accepted: "green", rejected: "red" };
const STATUS_LABEL: Record<string, string> = { draft: "черновик", ready: "готово", exported: "выгружено", accepted: "принято", rejected: "отклонено" };
const DOC_TYPES = [["3", "3 — назначение"], ["5", "5 — приостановление"], ["6", "6 — прекращение"], ["7", "7 — аннулирование"], ["8", "8 — возобновление"], ["9", "9 — восстановление"], ["10", "10 — индексация"], ["11", "11 — изменение"], ["12", "12 — продление"]];

export default function DecisionsPage({ info }: { info: AppInfo }) {
  const qc = useQueryClient();
  const { data: orgs = [] } = useQuery<Organization[]>({ queryKey: ["orgs"], queryFn: () => api("list_organizations") });
  const { data: profiles = [] } = useQuery<Profile[]>({ queryKey: ["profiles"], queryFn: () => api("list_profiles", { organizationId: null }) });
  const [orgId, setOrgId] = useState<string>();
  const [status, setStatus] = useState<string>();
  const [query, setQuery] = useState("");
  const { data = [], isFetching } = useQuery<Decision[]>({
    queryKey: ["decisions", orgId, status, query],
    queryFn: () => api("list_decisions", { filter: { organizationId: orgId ?? null, workflowStatus: status ?? null, query: query || null } }),
  });
  const [selected, setSelected] = useState<React.Key[]>([]);
  const [openEdit, setOpenEdit] = useState(false);
  const [form] = Form.useForm();
  const [issues, setIssues] = useState<Issue[] | null>(null);
  const [importReport, setImportReport] = useState<any>(null);

  const orgName = (id: string) => orgs.find((o) => o.id === id)?.name ?? id;

  const openNew = () => { form.resetFields(); form.setFieldsValue({ docTypeCode: "3", actionTypeCode: "1", historical: true, periods: [{ unitCode: "796" }] }); setOpenEdit(true); };
  const save = async () => {
    try {
      const v = await form.validateFields();
      await api("upsert_decision", { input: { ...v, id: null, periods: (v.periods ?? []).map((p: any) => ({ v: 1, ...p })) } });
      message.success("Решение создано"); setOpenEdit(false); qc.invalidateQueries({ queryKey: ["decisions"] });
    } catch (e) { message.error(errMsg(e)); }
  };
  const validate = async (id: string) => { try { setIssues(await api("validate_decision_cmd", { id })); } catch (e) { message.error(errMsg(e)); } };
  const markReady = async (id: string) => { try { await api("mark_decision_ready", { id }); message.success("Помечено готовым"); qc.invalidateQueries({ queryKey: ["decisions"] }); } catch (e) { message.error(errMsg(e)); } };
  const del = async (id: string) => { try { await api("delete_decision", { id }); qc.invalidateQueries({ queryKey: ["decisions"] }); } catch (e) { message.error(errMsg(e)); } };
  const exportSelected = async () => {
    if (selected.length === 0) { message.warning("Выберите решения"); return; }
    const orgIds = Array.from(new Set(data.filter((d) => selected.includes(d.id)).map((d) => d.organizationId)));
    try { const b = await api("export_create", { kind: "decisions", orgIds, entityIds: selected, outDir: null }); message.success(`Пакет ${b.id} создан (${b.rowCount} строк)`); setSelected([]); qc.invalidateQueries({ queryKey: ["decisions"] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const importTemplate = async () => {
    const p = await open({ multiple: false, filters: [{ name: "Таблицы", extensions: ["xlsx", "xls", "ods", "csv"] }] });
    if (typeof p !== "string") return;
    try { const r = await api("import_template", { path: p, options: { markAsExported: false, updateCitizens: false } }); setImportReport(r); qc.invalidateQueries({ queryKey: ["decisions"] }); }
    catch (e) { message.error(errMsg(e)); }
  };

  return (
    <div>
      <Space style={{ marginBottom: 12 }} wrap>
        <Select placeholder="ОНМСЗ" allowClear style={{ width: 260 }} value={orgId} onChange={setOrgId} options={orgs.map((o) => ({ value: o.id, label: o.name }))} />
        <Select placeholder="Статус" allowClear style={{ width: 160 }} value={status} onChange={setStatus} options={Object.entries(STATUS_LABEL).map(([v, l]) => ({ value: v, label: l }))} />
        <Input.Search placeholder="Номер решения / ФИО" allowClear style={{ width: 240 }} onSearch={setQuery} />
        <Button type="primary" onClick={openNew}>Создать решение</Button>
        <Button onClick={importTemplate} disabled={info.nodeRole !== "central"}>Импорт шаблона</Button>
        <Button disabled={info.nodeRole !== "central"} onClick={exportSelected}>Выгрузить выбранные</Button>
      </Space>
      <Table rowKey="id" size="small" loading={isFetching} dataSource={data} pagination={{ pageSize: 25 }}
        rowSelection={{ selectedRowKeys: selected, onChange: setSelected }}
        columns={[
          { title: "Номер", dataIndex: "decisionNumber", width: 120 },
          { title: "Дата", dataIndex: "decisionDate", width: 110 },
          { title: "Тип", dataIndex: "docTypeCode", width: 60 },
          { title: "ОНМСЗ", dataIndex: "organizationId", render: (v: string) => orgName(v) },
          { title: "КодМСЗ", dataIndex: "measureCode", width: 100 },
          { title: "ИД меры ЕЦП", dataIndex: "ecpMeasureId", width: 150 },
          { title: "Статус", dataIndex: "workflowStatus", width: 120, render: (v: string) => <Tag color={STATUS_COLOR[v]}>{STATUS_LABEL[v] ?? v}</Tag> },
          { title: "Действия", width: 330, render: (_: any, r: Decision) => (
            <Space size={4}>
              <Button size="small" onClick={() => validate(r.id)}>Проверить</Button>
              <Button size="small" disabled={r.workflowStatus !== "draft"} onClick={() => markReady(r.id)}>Готово</Button>
              <Popconfirm title="Удалить черновик?" onConfirm={() => del(r.id)}><Button size="small" danger disabled={r.workflowStatus !== "draft"}>Удалить</Button></Popconfirm>
            </Space>
          ) },
        ]} />
      <Modal width={820} open={openEdit} title="Новое решение (тип 3 — назначение)" onOk={save} onCancel={() => setOpenEdit(false)} okText="Сохранить" cancelText="Отмена">
        <Form form={form} layout="vertical">
          <Space size="large" wrap>
            <Form.Item name="organizationId" label="ОНМСЗ" rules={[{ required: true }]}><Select style={{ width: 280 }} options={orgs.map((o) => ({ value: o.id, label: o.name }))} /></Form.Item>
            <Form.Item name="profileId" label="Профиль" rules={[{ required: true }]}><Select style={{ width: 300 }} options={profiles.map((p) => ({ value: p.id, label: p.name }))} /></Form.Item>
          </Space>
          <Form.Item name="recipientId" label="Получатель (гражданин)" rules={[{ required: true }]}>
            <CitizenSelect />
          </Form.Item>
          <Space size="large" wrap>
            <Form.Item name="docTypeCode" label="Тип документа" rules={[{ required: true }]}><ClassifierSelect kind="doc_type" allowedCodes={DOC_TYPES.map(([v]) => v)} style={{ width: 240 }} /></Form.Item>
            <Form.Item name="actionTypeCode" label="Тип действия" rules={[{ required: true }]}><ClassifierSelect kind="action_type" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="decisionNumber" label="Номер решения" rules={[{ required: true }]}><Input style={{ width: 140 }} /></Form.Item>
            <Form.Item name="decisionDate" label="Дата решения (ГГГГ-ММ-ДД)" rules={[{ required: true }]}><Input style={{ width: 150 }} /></Form.Item>
            <Form.Item name="techDatetime" label="Тех. дата-время"><Input placeholder="2026-09-01T10:00" style={{ width: 160 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="basisCode" label="Основание"><ClassifierSelect kind="basis" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="applicationEcpNumber" label="№ заявления в ЕЦП"><Input style={{ width: 160 }} /></Form.Item>
            <Form.Item name="formCode" label="Форма"><ClassifierSelect kind="form" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="periodicityCode" label="Периодичность"><ClassifierSelect kind="periodicity" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="financingCode" label="Финансирование"><ClassifierSelect kind="financing" style={{ width: 240 }} /></Form.Item>
            <Form.Item name="externalMeasureId" label="ИД меры (пусто = сгенерировать)"><Input style={{ width: 220 }} /></Form.Item>
            <Form.Item name="historical" label="Исторические данные" valuePropName="checked"><Checkbox /></Form.Item>
          </Space>
          <Form.List name="periods">
            {(fields, { add, remove }) => (
              <div>
                <b>Периоды назначения</b>
                {fields.map((f) => (
                  <Space key={f.key} size="small" wrap style={{ display: "flex", marginTop: 8 }} align="baseline">
                    <Form.Item name={[f.name, "dateFrom"]} rules={[{ required: true }]} noStyle><Input placeholder="Дата с ГГГГ-ММ-ДД" style={{ width: 150 }} /></Form.Item>
                    <Form.Item name={[f.name, "dateTo"]} noStyle><Input placeholder="Дата по" style={{ width: 130 }} /></Form.Item>
                    <Form.Item name={[f.name, "amount"]} noStyle><Input placeholder="Сумма" style={{ width: 90 }} /></Form.Item>
                    <Form.Item name={[f.name, "unitCode"]} noStyle><ClassifierSelect kind="okei" style={{ width: 180 }} /></Form.Item>
                    <Form.Item name={[f.name, "monetaryEquivalent"]} noStyle><Input placeholder="Ден. эквивалент" style={{ width: 140 }} /></Form.Item>
                    <Button size="small" danger onClick={() => remove(f.name)}>×</Button>
                  </Space>
                ))}
                <Button size="small" style={{ marginTop: 8 }} onClick={() => add({ unitCode: "796" })}>+ период</Button>
              </div>
            )}
          </Form.List>
        </Form>
      </Modal>
      <Modal width={720} open={!!issues} title="Результат проверки" onCancel={() => setIssues(null)} footer={<Button onClick={() => setIssues(null)}>Закрыть</Button>}>
        {issues && (issues.length === 0
          ? <Alert type="success" showIcon message="Ошибок нет" />
          : <List size="small" dataSource={issues} renderItem={(i) => (
              <List.Item><Space><Tag color={i.severity === "error" ? "red" : i.severity === "warning" ? "orange" : "blue"}>{i.severity}</Tag><b>{i.code}</b> {i.message}</Space></List.Item>
            )} />)}
      </Modal>
      <Modal width={720} open={!!importReport} title="Импорт шаблона — отчёт" onCancel={() => setImportReport(null)} footer={<Button onClick={() => setImportReport(null)}>Закрыть</Button>}>
        {importReport && (<div>
          <p>Создано: {importReport.created}, обновлено: {importReport.updated}, пропущено: {importReport.skipped}</p>
          <p>Создано справочников: ОНМСЗ {importReport.createdOrgs}, мер {importReport.createdMeasures}, профилей {importReport.createdProfiles}</p>
          {importReport.errors?.length > 0 && <List size="small" header={<b>Ошибки</b>} dataSource={importReport.errors} renderItem={(e: any) => <List.Item>Строка {e.row}: {e.message}</List.Item>} />}
        </div>)}
      </Modal>
    </div>
  );
}

function CitizenSelect({ value, onChange }: any) {
  const [q, setQ] = useState("");
  const { data = [] } = useQuery<Citizen[]>({ queryKey: ["citizens-select", q], queryFn: () => api("list_citizens", { filter: { query: q || null, limit: 30 } }) });
  const options = useMemo(() => data.map((c) => ({ value: c.id, label: `${c.lastName} ${c.firstName} ${c.middleName ?? ""} — ${c.snils}` })), [data]);
  return <Select showSearch value={value} onChange={onChange} filterOption={false} onSearch={setQ} style={{ width: 460 }} options={options} placeholder="Поиск по ФИО или СНИЛС" />;
}
