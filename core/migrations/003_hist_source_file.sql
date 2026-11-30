-- Позволяет хранить несколько файлов статистики (по одному на ЛМСЗ) в одном пакете
-- и повторно импортировать только один файл, не затирая остальные.
ALTER TABLE hist_rows ADD COLUMN source_file TEXT;
CREATE INDEX ix_hist_rows_source ON hist_rows(batch_id, source, source_file);
