import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Tabs, Table, Button, Modal, Form, Input, Space, Popconfirm, message, Select, Switch, Alert } from "antd";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, errMsg } from "../../api/client";
import ClassifierSelect from "../../components/ClassifierSelect";
import type { AppInfo, Organization, Measure, Profile, Classifier } from "../../api/types";

const readOnly = (info: AppInfo) => info.nodeRole !== "central";

export default function DictionariesPage({ info }: { info: AppInfo }) {
  return (
    <Tabs
      items={[
        { key: "org", label: "ОНМСЗ", children: <OrganizationsTab ro={readOnly(info)} /> },
        { key: "measure", label: "Типовые меры", children: <MeasuresTab ro={readOnly(info)} /> },
        { key: "profile", label: "Локальные профили", children: <ProfilesTab ro={readOnly(info)} /> },
        { key: "classifiers", label: "Классификаторы", children: <ClassifiersTab ro={readOnly(info)} /> },
      ]}
    />
  );
}

function OrganizationsTab({ ro }: { ro: boolean }) {
  const qc = useQueryClient();
  const { data = [] } = useQuery<Organization[]>({ queryKey: ["orgs"], queryFn: () => api("list_organizations") });
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Organization | null>(null);
  const [form] = Form.useForm();
  const openModal = (o?: Organization) => { setEditing(o ?? null); form.setFieldsValue(o ?? { isActive: true }); setOpen(true); };
  const save = async () => {
    try {
      const v = await form.validateFields();
      await api("upsert_organization", { input: { ...v, id: editing?.id ?? null } });
      message.success("Сохранено"); setOpen(false); qc.invalidateQueries({ queryKey: ["orgs"] });
    } catch (e) { message.error(errMsg(e)); }
  };
  const del = async (id: string) => { try { await api("delete_organization", { id }); qc.invalidateQueries({ queryKey: ["orgs"] }); } catch (e) { message.error(errMsg(e)); } };
  return (
    <div>
      <Space style={{ marginBottom: 12 }} wrap><Button type="primary" disabled={ro} onClick={() => openModal()}>Добавить ОНМСЗ</Button></Space>
      <Table rowKey="id" size="small" dataSource={data} columns={[
        { title: "Наименование", dataIndex: "name" },
        { title: "Поставщик", dataIndex: "providerId", width: 100 },
        { title: "ИдентификаторОНМСЗ", dataIndex: "ecpOnmszId", width: 160 },
        { title: "ИНН", dataIndex: "inn", width: 130 },
        { title: "Регион", dataIndex: "regionCode", width: 90 },
        { title: "Действия", width: 160, render: (_: any, r: Organization) => (
          <Space><Button size="small" disabled={ro} onClick={() => openModal(r)}>Изменить</Button>
            <Popconfirm title="Удалить?" onConfirm={() => del(r.id)}><Button size="small" danger disabled={ro}>Удалить</Button></Popconfirm></Space>
        ) },
      ]} />
      <Modal width={760} open={open} title={editing ? "ОНМСЗ" : "Новый ОНМСЗ"} onOk={save} onCancel={() => setOpen(false)} okText="Сохранить" cancelText="Отмена">
        <Form form={form} layout="vertical">
          <Form.Item name="name" label="Наименование" rules={[{ required: true }]}><Input /></Form.Item>
          <Space size="large" wrap>
            <Form.Item name="providerId" label="ПоставщикИнформации" rules={[{ required: true }]}><Input /></Form.Item>
            <Form.Item name="regionCode" label="Код региона" rules={[{ required: true }]}><ClassifierSelect kind="region" style={{ width: 200 }} /></Form.Item>
          </Space>
          <Form.Item name="ecpOnmszId" label="ИдентификаторОНМСЗ в ЕЦП"><Input /></Form.Item>
          <Space size="large" wrap>
            <Form.Item name="inn" label="ИНН"><Input /></Form.Item>
            <Form.Item name="kpp" label="КПП"><Input /></Form.Item>
            <Form.Item name="ogrn" label="ОГРН"><Input /></Form.Item>
          </Space>
          <Form.Item name="oktmo" label="ОКТМО"><ClassifierSelect kind="oktmo" style={{ width: 220 }} /></Form.Item>
          <Form.Item name="address" label="Адрес"><Input /></Form.Item>
          <Form.Item name="isActive" label="Активен" valuePropName="checked"><Switch /></Form.Item>
        </Form>
      </Modal>
    </div>
  );
}

function MeasuresTab({ ro }: { ro: boolean }) {
  const qc = useQueryClient();
  const { data = [] } = useQuery<Measure[]>({ queryKey: ["measures"], queryFn: () => api("list_measures") });
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Measure | null>(null);
  const [form] = Form.useForm();
  const openModal = (m?: Measure) => { setEditing(m ?? null); form.setFieldsValue(m ?? { isActive: true }); setOpen(true); };
  const save = async () => {
    try { const v = await form.validateFields(); await api("upsert_measure", { input: { ...v, id: editing?.id ?? null } }); message.success("Сохранено"); setOpen(false); qc.invalidateQueries({ queryKey: ["measures"] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const del = async (id: string) => { try { await api("delete_measure", { id }); qc.invalidateQueries({ queryKey: ["measures"] }); } catch (e) { message.error(errMsg(e)); } };
  return (
    <div>
      <Space style={{ marginBottom: 12 }}><Button type="primary" disabled={ro} onClick={() => openModal()}>Добавить меру</Button></Space>
      <Table rowKey="id" size="small" dataSource={data} columns={[
        { title: "КодМСЗ", dataIndex: "code", width: 120 },
        { title: "Наименование", dataIndex: "name" },
        { title: "ОКЕИ", dataIndex: "defaultUnitCode", width: 90 },
        { title: "Действия", width: 160, render: (_: any, r: Measure) => (<Space><Button size="small" disabled={ro} onClick={() => openModal(r)}>Изменить</Button><Popconfirm title="Удалить?" onConfirm={() => del(r.id)}><Button size="small" danger disabled={ro}>Удалить</Button></Popconfirm></Space>) },
      ]} />
      <Modal width={760} open={open} title="Типовая мера" onOk={save} onCancel={() => setOpen(false)} okText="Сохранить" cancelText="Отмена">
        <Form form={form} layout="vertical">
          <Space size="large" wrap><Form.Item name="code" label="КодМСЗ" rules={[{ required: true }]}><Input /></Form.Item></Space>
          <Form.Item name="name" label="Наименование" rules={[{ required: true }]}><Input /></Form.Item>
          <Space size="large" wrap>
            <Form.Item name="defaultFormCode" label="Форма"><ClassifierSelect kind="form" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="defaultPeriodicityCode" label="Периодичность"><ClassifierSelect kind="periodicity" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="defaultFinancingCode" label="Финансирование"><ClassifierSelect kind="financing" style={{ width: 220 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="defaultBasisCode" label="Основание"><ClassifierSelect kind="basis" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="defaultUnitCode" label="ОКЕИ"><ClassifierSelect kind="okei" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="defaultAmount" label="Сумма"><Input /></Form.Item>
          </Space>
        </Form>
      </Modal>
    </div>
  );
}

function ProfilesTab({ ro }: { ro: boolean }) {
  const qc = useQueryClient();
  const { data: orgs = [] } = useQuery<Organization[]>({ queryKey: ["orgs"], queryFn: () => api("list_organizations") });
  const { data: measures = [] } = useQuery<Measure[]>({ queryKey: ["measures"], queryFn: () => api("list_measures") });
  const { data = [] } = useQuery<Profile[]>({ queryKey: ["profiles"], queryFn: () => api("list_profiles", { organizationId: null }) });
  const [open, setOpen] = useState(false); const [editing, setEditing] = useState<Profile | null>(null); const [form] = Form.useForm();
  const openModal = (p?: Profile) => { setEditing(p ?? null); form.setFieldsValue(p ?? { factDateRule: "last_day", defaultAmount: "0", isActive: true }); setOpen(true); };
  const save = async () => { try { const v = await form.validateFields(); await api("upsert_profile", { input: { ...v, id: editing?.id ?? null } }); message.success("Сохранено"); setOpen(false); qc.invalidateQueries({ queryKey: ["profiles"] }); } catch (e) { message.error(errMsg(e)); } };
  const del = async (id: string) => { try { await api("delete_profile", { id }); qc.invalidateQueries({ queryKey: ["profiles"] }); } catch (e) { message.error(errMsg(e)); } };
  const orgName = (id: string) => orgs.find((o) => o.id === id)?.name ?? id;
  return (
    <div>
      <Space style={{ marginBottom: 12 }}><Button type="primary" disabled={ro} onClick={() => openModal()}>Добавить профиль</Button></Space>
      <Table rowKey="id" size="small" dataSource={data} columns={[
        { title: "Название", dataIndex: "name" },
        { title: "ОНМСЗ", dataIndex: "organizationId", render: (v: string) => orgName(v) },
        { title: "ЛМСЗ", dataIndex: "localMeasureCode", width: 140 },
        { title: "Категория", dataIndex: "localCategoryCode", width: 180 },
        { title: "Действия", width: 160, render: (_: any, r: Profile) => (<Space><Button size="small" disabled={ro} onClick={() => openModal(r)}>Изменить</Button><Popconfirm title="Удалить?" onConfirm={() => del(r.id)}><Button size="small" danger disabled={ro}>Удалить</Button></Popconfirm></Space>) },
      ]} />
      <Modal width={840} open={open} title="Локальный профиль" onOk={save} onCancel={() => setOpen(false)} okText="Сохранить" cancelText="Отмена">
        <Form form={form} layout="vertical">
          <Space size="large" wrap>
            <Form.Item name="organizationId" label="ОНМСЗ" rules={[{ required: true }]}><Select style={{ width: 260 }} options={orgs.map((o) => ({ value: o.id, label: o.name }))} /></Form.Item>
            <Form.Item name="measureId" label="Типовая мера" rules={[{ required: true }]}><Select style={{ width: 260 }} options={measures.map((m) => ({ value: m.id, label: `${m.code} ${m.name}` }))} /></Form.Item>
          </Space>
          <Form.Item name="name" label="Название" rules={[{ required: true }]}><Input /></Form.Item>
          <Space size="large" wrap>
            <Form.Item name="localMeasureUuid" label="КодЛМСЗ (GUID)" rules={[{ required: true }]}><Input style={{ width: 300 }} /></Form.Item>
            <Form.Item name="localMeasureCode" label="ЛМСЗ" rules={[{ required: true }]}><Input style={{ width: 180 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="localCategoryUuid" label="КодЛокальнойКатегории (GUID)" rules={[{ required: true }]}><Input style={{ width: 300 }} /></Form.Item>
            <Form.Item name="localCategoryCode" label="Категория" rules={[{ required: true }]}><Input style={{ width: 200 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="formCode" label="Форма" rules={[{ required: true }]}><ClassifierSelect kind="form" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="periodicityCode" label="Периодичность" rules={[{ required: true }]}><ClassifierSelect kind="periodicity" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="financingCode" label="Финансирование" rules={[{ required: true }]}><ClassifierSelect kind="financing" style={{ width: 240 }} /></Form.Item>
            <Form.Item name="basisCode" label="Основание" rules={[{ required: true }]}><ClassifierSelect kind="basis" style={{ width: 200 }} /></Form.Item>
            <Form.Item name="unitCode" label="ОКЕИ" rules={[{ required: true }]}><ClassifierSelect kind="okei" style={{ width: 200 }} /></Form.Item>
          </Space>
          <Space size="large" wrap>
            <Form.Item name="defaultAmount" label="Сумма по умолчанию"><Input style={{ width: 120 }} /></Form.Item>
            <Form.Item name="defaultStatusFactCode" label="Статус факта"><ClassifierSelect kind="status_fact" style={{ width: 220 }} /></Form.Item>
            <Form.Item name="factDateRule" label="Правило даты факта"><Select style={{ width: 160 }} options={[{ value: "first_day", label: "Первое число" }, { value: "last_day", label: "Последнее число" }, { value: "manual", label: "Вручную" }]} /></Form.Item>
          </Space>
        </Form>
      </Modal>
    </div>
  );
}

const KINDS = ["doc_type", "action_type", "form", "periodicity", "financing", "basis", "status_fact", "reason_status", "okei", "region", "oktmo", "delivery_method", "es_type", "es_block_reason", "tru"];

function ClassifiersTab({ ro }: { ro: boolean }) {
  const qc = useQueryClient();
  const [kind, setKind] = useState("doc_type");
  const { data = [] } = useQuery<Classifier[]>({ queryKey: ["classifiers", kind], queryFn: () => api("list_classifiers", { kind }) });
  const [form] = Form.useForm();
  const add = async () => {
    try { const v = await form.validateFields(); await api("upsert_classifier", { kind, code: v.code, name: v.name, sortOrder: Number(v.sortOrder ?? 0), isActive: true }); form.resetFields(); qc.invalidateQueries({ queryKey: ["classifiers", kind] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const del = async (code: string) => { try { await api("delete_classifier", { kind, code }); qc.invalidateQueries({ queryKey: ["classifiers", kind] }); } catch (e) { message.error(errMsg(e)); } };
  const fillBase = async () => {
    try { await api("seed_defaults_cmd"); message.success("Базовые справочники заполнены"); qc.invalidateQueries({ queryKey: ["classifiers", kind] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const importFile = async () => {
    const p = await open({ multiple: false, filters: [{ name: "Таблицы", extensions: ["csv", "xlsx", "xls", "ods"] }] });
    if (typeof p !== "string") return;
    try { const r = await api("import_classifiers", { path: p, kind }); message.success(`Импортировано: ${r.imported}, пропущено: ${r.skipped}, видов: ${r.kinds}`); qc.invalidateQueries({ queryKey: ["classifiers", kind] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const exportFile = async () => {
    try { const p = await api("export_classifiers"); message.success("Экспорт: " + p); openPath(p); }
    catch (e) { message.error(errMsg(e)); }
  };
  return (
    <div>
      <Space style={{ marginBottom: 12 }}>
        <span>Справочник:</span>
        <Select style={{ width: 220 }} value={kind} onChange={setKind} options={KINDS.map((k) => ({ value: k, label: k }))} />
        <Button disabled={ro} onClick={fillBase}>Заполнить базовые</Button>
        <Button disabled={ro} onClick={importFile}>Импорт CSV/XLSX</Button>
        <Button onClick={exportFile}>Экспорт CSV</Button>
        <Form form={form} layout="inline" onFinish={add}>
          <Form.Item name="code" rules={[{ required: true }]}><Input placeholder="Код" style={{ width: 120 }} /></Form.Item>
          <Form.Item name="name" rules={[{ required: true }]}><Input placeholder="Наименование" style={{ width: 240 }} /></Form.Item>
          <Button type="primary" htmlType="submit" disabled={ro}>Добавить</Button>
        </Form>
      </Space>
      <Alert
        type="info" showIcon style={{ marginBottom: 12 }}
        message="Заполнено из официальных документов СФР: doc_type, action_type, form, periodicity, basis, status_fact, delivery_method, es_type, es_block_reason, okei (383/796/359/744)."
        description="Источники финансирования, причины неоплаты/отказа/отмены, регионы, ОКТМО и ТРУ в открытых документах не перечислены — загрузите их из ЕСНСИ через «Импорт CSV/XLSX»: колонки Вид;Код;Наименование (или Код;Наименование для выбранного вида)."
      />
      <Table rowKey="code" size="small" dataSource={data} columns={[
        { title: "Код", dataIndex: "code", width: 160 },
        { title: "Наименование", dataIndex: "name" },
        { title: "", width: 120, render: (_: any, r: Classifier) => (<Popconfirm title="Удалить?" onConfirm={() => del(r.code)}><Button size="small" danger disabled={ro}>Удалить</Button></Popconfirm>) },
      ]} />
    </div>
  );
}
