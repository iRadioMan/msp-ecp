import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Table, Button, Space, Input, Select, Modal, Form, message, Tag, Popconfirm, Alert, Radio } from "antd";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errMsg } from "../../api/client";
import type { AppInfo, Citizen } from "../../api/types";

const STATE_COLOR: Record<string, string> = { unverified: "default", accepted: "green", failed: "red" };
const STATE_LABEL: Record<string, string> = { unverified: "не проверен", accepted: "принят", failed: "отклонён" };

export default function CitizensPage({ info }: { info: AppInfo }) {
  const qc = useQueryClient();
  const [query, setQuery] = useState("");
  const [state, setState] = useState<string | undefined>();
  const { data = [], isFetching } = useQuery<Citizen[]>({
    queryKey: ["citizens", query, state],
    queryFn: () => api("list_citizens", { filter: { query: query || null, verificationState: state ?? null } }),
  });
  const [openEdit, setOpenEdit] = useState(false);
  const [editing, setEditing] = useState<Citizen | null>(null);
  const [form] = Form.useForm();
  const [openImport, setOpenImport] = useState(false);
  const [importPath, setImportPath] = useState<string>();
  const [preview, setPreview] = useState<any>(null);
  const [mode, setMode] = useState("skip_existing");

  const openModal = (c?: Citizen) => { setEditing(c ?? null); form.setFieldsValue(c ?? {}); setOpenEdit(true); };
  const save = async () => {
    try { const v = await form.validateFields(); await api("upsert_citizen", { input: { ...v, id: editing?.id ?? null } }); message.success("Сохранено"); setOpenEdit(false); qc.invalidateQueries({ queryKey: ["citizens"] }); }
    catch (e) { message.error(errMsg(e)); }
  };
  const del = async (id: string) => { try { await api("delete_citizen", { id }); qc.invalidateQueries({ queryKey: ["citizens"] }); } catch (e) { message.error(errMsg(e)); } };

  const pickFile = async () => {
    const p = await open({ multiple: false, filters: [{ name: "Таблицы", extensions: ["xlsx", "xls", "ods", "csv"] }] });
    if (typeof p === "string") { setImportPath(p); setPreview(null); try { setPreview(await api("preview_citizens_import", { path: p })); } catch (e) { message.error(errMsg(e)); } }
  };
  const applyImport = async () => {
    if (!importPath) return;
    try { const r = await api("apply_citizens_import", { path: importPath, mode }); message.success(`Импортировано: ${r.imported}, обновлено: ${r.updated}, пропущено: ${r.skipped}, ошибок: ${r.errors.length}`); qc.invalidateQueries({ queryKey: ["citizens"] }); }
    catch (e) { message.error(errMsg(e)); }
  };

  return (
    <div>
      <Space style={{ marginBottom: 12 }} wrap>
        <Input.Search placeholder="ФИО или СНИЛС" allowClear style={{ width: 260 }} onSearch={setQuery} />
        <Select placeholder="Статус проверки" allowClear style={{ width: 200 }} value={state} onChange={setState}
          options={[{ value: "unverified", label: "Не проверен" }, { value: "accepted", label: "Принят" }, { value: "failed", label: "Отклонён" }]} />
        <Button type="primary" onClick={() => openModal()}>Добавить гражданина</Button>
        <Button onClick={() => { setOpenImport(true); setPreview(null); setImportPath(undefined); }}>Импорт списка</Button>
      </Space>
      <Table rowKey="id" size="small" loading={isFetching} dataSource={data} pagination={{ pageSize: 20 }} columns={[
        { title: "СНИЛС", dataIndex: "snils", width: 140 },
        { title: "Фамилия", dataIndex: "lastName" },
        { title: "Имя", dataIndex: "firstName" },
        { title: "Отчество", dataIndex: "middleName" },
        { title: "Дата рождения", render: (_: any, r: Citizen) => r.birthDate ?? (r.birthYear ? `${r.birthDay ?? ""}.${r.birthMonth ?? ""}.${r.birthYear}` : "") },
        { title: "Группа", dataIndex: "groupLabel", width: 100 },
        { title: "Проверка", dataIndex: "verificationState", width: 130, render: (v: string) => <Tag color={STATE_COLOR[v]}>{STATE_LABEL[v] ?? v}</Tag> },
        { title: "Действия", width: 180, render: (_: any, r: Citizen) => (<Space><Button size="small" onClick={() => openModal(r)}>Изменить</Button><Popconfirm title="Удалить?" onConfirm={() => del(r.id)}><Button size="small" danger>Удалить</Button></Popconfirm></Space>) },
      ]} />
      <Modal width={760} open={openEdit} title={editing ? "Гражданин" : "Новый гражданин"} onOk={save} onCancel={() => setOpenEdit(false)} okText="Сохранить" cancelText="Отмена">
        <Form form={form} layout="vertical">
          <Form.Item name="snils" label="СНИЛС (11 цифр)" rules={[{ required: true }]}><Input disabled={!!editing} /></Form.Item>
          <Space size="large" wrap>
            <Form.Item name="lastName" label="Фамилия" rules={[{ required: true }]}><Input /></Form.Item>
            <Form.Item name="firstName" label="Имя" rules={[{ required: true }]}><Input /></Form.Item>
            <Form.Item name="middleName" label="Отчество"><Input /></Form.Item>
          </Space>
          <Form.Item name="birthDate" label="Дата рождения (ГГГГ-ММ-ДД)"><Input placeholder="2015-06-05" /></Form.Item>
          <Space size="large" wrap>
            <Form.Item name="birthDay" label="День (особая)"><Input style={{ width: 100 }} /></Form.Item>
            <Form.Item name="birthMonth" label="Месяц"><Input style={{ width: 100 }} /></Form.Item>
            <Form.Item name="birthYear" label="Год"><Input style={{ width: 100 }} /></Form.Item>
          </Space>
          <Form.Item name="groupLabel" label="Группа/класс"><Input /></Form.Item>
          <Form.Item name="notes" label="Примечание"><Input.TextArea rows={2} /></Form.Item>
        </Form>
      </Modal>
      <Modal width={760} open={openImport} title="Импорт списка граждан" onCancel={() => setOpenImport(false)}
        footer={<Space><Button onClick={pickFile}>Выбрать файл</Button><Button type="primary" onClick={applyImport} disabled={!importPath}>Применить</Button></Space>}>
        <Space direction="vertical" style={{ width: "100%" }}>
          <Input value={importPath} readOnly placeholder="Файл не выбран" />
          <Radio.Group value={mode} onChange={(e) => setMode(e.target.value)}>
            <Radio.Button value="skip_existing">Пропускать существующих</Radio.Button>
            <Radio.Button value="fill_empty">Обновлять только пустые поля</Radio.Button>
            <Radio.Button value="update_all">Обновлять все</Radio.Button>
          </Radio.Group>
          {preview && (
            <>
              <Alert type="info" showIcon message={`Валидных: ${preview.valid}, ошибок: ${preview.invalid}, дублей: ${preview.duplicates}`} />
              <Table size="small" rowKey={(r: any) => String(r.row)} pagination={{ pageSize: 8 }} dataSource={preview.rows} columns={[
                { title: "Стр.", dataIndex: "row", width: 60 }, { title: "СНИЛС", dataIndex: "snils", width: 130 },
                { title: "Фамилия", dataIndex: "lastName" }, { title: "Имя", dataIndex: "firstName" },
                { title: "Статус", dataIndex: "status", width: 150 }, { title: "Сообщение", dataIndex: "message" },
              ]} />
            </>
          )}
        </Space>
      </Modal>
    </div>
  );
}
