import { Layout, Menu, Tag, Typography } from "antd";
import {
  DatabaseOutlined, TeamOutlined, FileTextOutlined, CalendarOutlined,
  CloudUploadOutlined, SyncOutlined, SettingOutlined, HistoryOutlined,
} from "@ant-design/icons";
import { useLocation, useNavigate } from "react-router-dom";
import type { AppInfo } from "../api/types";

const { Header, Sider, Content } = Layout;

export default function AppLayout({ info, children }: { info: AppInfo; children: React.ReactNode }) {
  const nav = useNavigate();
  const loc = useLocation();
  const allItems = [
    { key: "/dictionaries", icon: <DatabaseOutlined />, label: "Справочники" },
    { key: "/citizens", icon: <TeamOutlined />, label: "Граждане" },
    { key: "/decisions", icon: <FileTextOutlined />, label: "Решения" },
    { key: "/facts", icon: <CalendarOutlined />, label: "Факты" },
    { key: "/exports", icon: <CloudUploadOutlined />, label: "Выгрузки и протоколы" },
    { key: "/history", icon: <HistoryOutlined />, label: "Исторический импорт" },
    { key: "/sync", icon: <SyncOutlined />, label: "Синхронизация" },
    { key: "/settings", icon: <SettingOutlined />, label: "Настройки" },
  ];
  const items = info.nodeRole === "central" ? allItems : allItems.filter((i) => i.key !== "/history");
  const selected = items.find((i) => loc.pathname.startsWith(i.key))?.key ?? "/decisions";
  return (
    <Layout style={{ height: "100vh", overflow: "hidden" }}>
      <Sider
        theme="light"
        width={260}
        style={{ height: "100vh", borderRight: "1px solid #f0f0f0", overflow: "hidden" }}
      >
        <div style={{ height: "100%", display: "flex", flexDirection: "column" }}>
          <div style={{ padding: 16, fontWeight: 600, fontSize: 16, flex: "0 0 auto" }}>МСП-Экспорт</div>
          <div style={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
            <Menu mode="inline" selectedKeys={[selected]} items={items} onClick={(e) => nav(e.key)} />
          </div>
        </div>
      </Sider>
      <Layout style={{ height: "100vh", overflow: "hidden", display: "flex", flexDirection: "column" }}>
        <Header
          style={{
            flex: "0 0 auto",
            background: "#fff",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            paddingInline: 24,
            borderBottom: "1px solid #f0f0f0",
          }}
        >
          <Typography.Text type="secondary">ГИС ЕЦП — размещение сведений о МСЗ(П)</Typography.Text>
          <div>
            <Tag>v{info.appVersion}</Tag>
            <Tag color={info.nodeRole === "central" ? "green" : "blue"}>
              {info.nodeRole === "central" ? "Центральный узел" : "Узел-satellite"}
            </Tag>
            <Tag>регион {info.regionCode ?? "—"}</Tag>
          </div>
        </Header>
        <Content style={{ flex: 1, minHeight: 0, overflow: "auto", margin: 16 }}>{children}</Content>
      </Layout>
    </Layout>
  );
}
