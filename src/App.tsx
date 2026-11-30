import { useQuery } from "@tanstack/react-query";
import { Spin, Result, Button } from "antd";
import { Navigate, Route, Routes } from "react-router-dom";
import { api } from "./api/client";
import type { AppInfo } from "./api/types";
import AppLayout from "./components/AppLayout";
import SetupPage from "./features/setup/SetupPage";
import DictionariesPage from "./features/dictionaries/DictionariesPage";
import CitizensPage from "./features/citizens/CitizensPage";
import DecisionsPage from "./features/decisions/DecisionsPage";
import FactsPage from "./features/facts/FactsPage";
import ExportsPage from "./features/exports/ExportsPage";
import SyncPage from "./features/sync/SyncPage";
import SettingsPage from "./features/settings/SettingsPage";
import HistoricalImportPage from "./features/history/HistoricalImportPage";

export default function App() {
  const { data, isLoading, error, refetch } = useQuery<AppInfo>({
    queryKey: ["app_info"],
    queryFn: () => api<AppInfo>("app_info"),
    retry: false,
  });

  if (isLoading) return <div style={{ display: "flex", justifyContent: "center", marginTop: 120 }}><Spin size="large" /></div>;
  if (error) return <Result status="error" title="Ошибка запуска" subTitle={String(error)} />;
  if (!data) return null;

  if (data.firstRun) {
    return <SetupPage info={data} onDone={() => refetch()} />;
  }

  return (
    <AppLayout info={data}>
      <Routes>
        <Route path="/" element={<Navigate to="/decisions" replace />} />
        <Route path="/dictionaries" element={<DictionariesPage info={data} />} />
        <Route path="/citizens" element={<CitizensPage info={data} />} />
        <Route path="/decisions" element={<DecisionsPage info={data} />} />
        <Route path="/facts" element={<FactsPage info={data} />} />
        <Route path="/exports" element={<ExportsPage info={data} />} />
        <Route path="/sync" element={<SyncPage info={data} />} />
        <Route path="/settings" element={<SettingsPage info={data} />} />
        <Route path="/history" element={<HistoricalImportPage info={data} />} />
        <Route path="*" element={<Result status="404" title="Страница не найдена" extra={<Button onClick={() => (window.location.hash = "#/decisions")}>На главную</Button>} />} />
      </Routes>
    </AppLayout>
  );
}
