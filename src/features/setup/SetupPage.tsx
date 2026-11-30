import { Card, Form, Input, Select, Button, Typography, Alert, message, Space } from "antd";
import { api, errMsg } from "../../api/client";
import type { AppInfo } from "../../api/types";

export default function SetupPage({ info, onDone }: { info: AppInfo; onDone: () => void }) {
  const [form] = Form.useForm();
  const role = Form.useWatch("role", form) ?? "central";
  const submit = async () => {
    try {
      const v = await form.validateFields();
      await api("setup_first_run", {
        role: v.role,
        providerId: v.providerId,
        regionCode: v.regionCode,
        passphrase: v.passphrase ?? null,
      });
      message.success("Первый запуск настроен");
      onDone();
    } catch (e) {
      message.error(errMsg(e));
    }
  };
  return (
    <div style={{ maxWidth: 640, margin: "60px auto" }}>
      <Card title="Первый запуск МСП-Экспорт">
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 16 }}
          message="Выберите роль узла"
          description="Центральный узел ведёт справочники, выгружает в ЕЦП и импортирует протоколы. Satellite вводит граждан, решения и факты; справочники, ОНМСЗ, меры и профили он получает пакетами синхронизации. Выгрузка в ЕЦП и протоколы — только на центральном узле."
        />
        <Form form={form} layout="vertical" initialValues={{ role: "central" }}>
          <Form.Item name="role" label="Роль узла" rules={[{ required: true }]}>
            <Select options={[{ value: "central", label: "Центральный узел" }, { value: "satellite", label: "Satellite (ввод граждан, решений и фактов)" }]} />
          </Form.Item>
          <Space style={{ display: "flex" }} size="large">
            <Form.Item name="providerId" label="ПоставщикИнформации" rules={[{ required: true }]}>
              <Input placeholder="5184" style={{ width: 220 }} />
            </Form.Item>
            <Form.Item name="regionCode" label="Код региона (ССРФ)" rules={[{ required: true }]}>
              <Input placeholder="22" style={{ width: 160 }} />
            </Form.Item>
          </Space>
          <Form.Item name="passphrase" label={role === "satellite" ? "Парольная фраза обмена (обязательно)" : "Парольная фраза обмена (рекомендуется)"} rules={role === "satellite" ? [{ required: true }] : []}>
            <Input.Password placeholder="Не хранится; хранится только верификатор" />
          </Form.Item>
          <Typography.Paragraph type="secondary">Каталог данных: {info.dataDir}</Typography.Paragraph>
          <Button type="primary" onClick={submit}>Настроить и продолжить</Button>
        </Form>
      </Card>
    </div>
  );
}
