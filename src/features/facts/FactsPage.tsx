import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Table, Button, Space, Select, Input, Modal, Form, message, Tag, Popconfirm, Checkbox, Alert } from "antd";
import { api, errMsg } from "../../api/client";
import type { AppInfo, Fact, Organization, Issue } from "../../api/types";

const STATUS_COLOR: Record<string, string> = { draft: "default", ready: "blue", exported: "orange", accepted: "green", rejected: "red", annulled: "purple" };
const STATUS_LABEL: Record<string, string> = { draft: "черновик", ready: "готово", exported: "выгружено", accepted: "принято", rejected: "отклонено", annulled: "аннулировано" };

export default function FactsPage({ info }: { info: AppInfo }) {
  const qc = useQueryClient();
  const { data: orgs = [] } = useQuery<Organization[]>({ queryKey: ["orgs"], queryFn: () => api("list_organizations") });
  const [orgId, setOrgId] = useState<string>();
  const [month, setMonth] = useState<string>(new Date().toISOString().slice(0, 7));
  const [status, setStatus] = useState<string>();
  const { data = [], isFetching } = useQuery<Fact[]>({
    queryKey: ["facts", orgId, month, status],
    queryFn: () => api("list_facts", { filter: { organizationId: orgId ?? null, month: month || null, workflowStatus: status ?? null } }),
  });
  const [selected, setSelected] = useState<React.Key[]>([]);
  const [genOpen, setGenOpen] = useState(false);
  const [dupOpen, setDupOpen] = useState(false);
  const [msg, setMsg] = useState<string>();
  const [form] = Form.useForm();
  const [dupForm] = Form.useForm();
  const [issues, setIssues] = useState<Issue[] | null>(null);

  const generate = async () => {
    try { const v = await form.validateFields(); const r = await api("generate_facts", { orgId: v.orgId, profileId: null, month: v.month }); setMsg(`Создано: ${r.created}, пропущено: ${r.skipped}`); setGenOpen(false); qc.invalidateQueries({ queryKey: ["facts"] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const duplicate = async () => {
    try { const v = await dupForm.validateFields(); const r = await api("duplicate_month", { sourceMonth: v.source, targetMonth: v.target, orgId: v.orgId ?? null, profileId: null, includeExported: !!v.includeExported }); setMsg(`Дублировано: создано ${r.created}, пропущено ${r.skipped}`); setDupOpen(false); qc.invalidateQueries({ queryKey: ["facts"] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const del = async (id: string) => { try { await api("delete_fact", { id }); qc.invalidateQueries({ queryKey: ["facts"] }); } catch (e) { message.error(errMsg(e)); } };
  const annul = async (id: string) => { try { await api("create_annulment", { factId: id }); message.success("Создан черновик аннулирования (тип 16)"); qc.invalidateQueries({ queryKey: ["facts"] }); } catch (e) { message.error(errMsg(e)); } };
  const validate = async (id: string) => { try { setIssues(await api("validate_fact_cmd", { id })); } catch (e) { message.error(errMsg(e)); } };
  const exportSelected = async () => {
    if (selected.length === 0) { message.warning("Выберите факты"); return; }
    const orgIds = Array.from(new Set(data.filter((f) => selected.includes(f.id)).map((f) => f.organizationId)));
    try { const b = await api("export_create", { kind: "facts", orgIds, entityIds: selected, outDir: null }); message.success(`Пакет фактов ${b.id} создан`); setSelected([]); qc.invalidateQueries({ queryKey: ["facts"] }); }
    catch (e) { message.error(errMsg(e)); }
  };

  return (
    <div>
      <Space style={{ marginBottom: 12 }} wrap>
        <Select placeholder="ОНМСЗ" allowClear style={{ width: 240 }} value={orgId} onChange={setOrgId} options={orgs.map((o) => ({ value: o.id, label: o.name }))} />
        <Input value={month} onChange={(e) => setMonth(e.target.value)} placeholder="ГГГГ-ММ" style={{ width: 120 }} />
        <Select placeholder="Статус" allowClear style={{ width: 140 }} value={status} onChange={setStatus} options={Object.entries(STATUS_LABEL).map(([v, l]) => ({ value: v, label: l }))} />
        <Button type="primary" onClick={() => { form.resetFields(); form.setFieldsValue({ month }); setGenOpen(true); }}>Сгенерировать из решений</Button>
        <Button onClick={() => { dupForm.resetFields(); dupForm.setFieldsValue({ target: month }); setDupOpen(true); }}>Дублировать месяц</Button>
        <Button disabled={info.nodeRole !== "central"} onClick={exportSelected}>Выгрузить выбранные</Button>
      </Space>
      {info.nodeRole !== "central" && (
        <Alert style={{ marginBottom: 12 }} type="info" showIcon
          message="Ввод и проверка фактов доступны на этом узле. Выгрузка в ЕЦП и импорт протоколов выполняются только на центральном узле." />
      )}
      {msg && <Alert style={{ marginBottom: 12 }} type="info" showIcon closable message={msg} onClose={() => setMsg(undefined)} />}
      <Table rowKey="id" size="small" loading={isFetching} dataSource={data} pagination={{ pageSize: 25 }}
        rowSelection={{ selectedRowKeys: selected, onChange: setSelected }}
        columns={[
          { title: "КодМСЗ", dataIndex: "measureCode", width: 100 },
          { title: "Период", render: (_: any, r: Fact) => `${r.periodFrom} — ${r.periodTo}`, width: 220 },
          { title: "Сумма", dataIndex: "amount", width: 90 },
          { title: "ОКЕИ", dataIndex: "unitCode", width: 70 },
          { title: "Дата факта", dataIndex: "factDate", width: 110 },
          { title: "Тип", dataIndex: "docTypeCode", width: 60 },
          { title: "Статус", dataIndex: "workflowStatus", width: 120, render: (v: string) => <Tag color={STATUS_COLOR[v]}>{STATUS_LABEL[v] ?? v}</Tag> },
          { title: "Ошибка", dataIndex: "lastError", ellipsis: true },
          { title: "Действия", width: 300, render: (_: any, r: Fact) => (
            <Space size={4}>
              <Button size="small" onClick={() => validate(r.id)}>Проверить</Button>
              {r.workflowStatus === "accepted" && <Button size="small" onClick={() => annul(r.id)}>Аннулировать</Button>}
              <Popconfirm title="Удалить черновик?" onConfirm={() => del(r.id)}><Button size="small" danger disabled={r.workflowStatus !== "draft"}>Удалить</Button></Popconfirm>
            </Space>
          ) },
        ]} />
      <Modal open={genOpen} title="Сгенерировать факты из решений" onOk={generate} onCancel={() => setGenOpen(false)} okText="Создать" cancelText="Отмена">
        <Form form={form} layout="vertical">
          <Form.Item name="orgId" label="ОНМСЗ" rules={[{ required: true }]}><Select options={orgs.map((o) => ({ value: o.id, label: o.name }))} /></Form.Item>
          <Form.Item name="month" label="Месяц (ГГГГ-ММ)" rules={[{ required: true }]}><Input /></Form.Item>
        </Form>
      </Modal>
      <Modal open={dupOpen} title="Дублировать факты в новый месяц" onOk={duplicate} onCancel={() => setDupOpen(false)} okText="Дублировать" cancelText="Отмена">
        <Form form={dupForm} layout="vertical">
          <Form.Item name="source" label="Исходный месяц (ГГГГ-ММ)" rules={[{ required: true }]}><Input placeholder="2026-09" /></Form.Item>
          <Form.Item name="target" label="Целевой месяц (ГГГГ-ММ)" rules={[{ required: true }]}><Input placeholder="2026-10" /></Form.Item>
          <Form.Item name="orgId" label="ОНМСЗ (необязательно)"><Select allowClear options={orgs.map((o) => ({ value: o.id, label: o.name }))} /></Form.Item>
          <Form.Item name="includeExported" valuePropName="checked"><Checkbox>Включать выгруженные (не принятые) факты</Checkbox></Form.Item>
        </Form>
      </Modal>
      <Modal width={720} open={!!issues} title="Результат проверки факта" onCancel={() => setIssues(null)} footer={<Button onClick={() => setIssues(null)}>Закрыть</Button>}>
        {issues && (issues.length === 0 ? <Alert type="success" showIcon message="Ошибок нет" /> : issues.map((i, k) => <div key={k}><Tag color={i.severity === "error" ? "red" : "orange"}>{i.severity}</Tag> <b>{i.code}</b> {i.message}</div>))}
      </Modal>
    </div>
  );
}
