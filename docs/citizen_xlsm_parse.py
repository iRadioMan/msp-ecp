# -*- coding: utf-8 -*-
"""Сбор граждан из выгрузок ЕГИССО (.xlsm) в один CSV.

Структура листа List1: столбцы A..AQ, первые 5 строк служебные,
данные с 6-й строки. E=СНИЛС, F=Фамилия, G=Имя, H=Отчество,
J=Дата рождения.

По умолчанию дубликаты по СНИЛС объединяются (берётся более
свежая запись, пустые поля заполняются из более старой).
Флаг --all сохраняет все строки из всех файлов.

Примеры:
    python parse_egisso.py
    python parse_egisso.py --root C:\\ЕГИССО -o C:\\ЕГИССО\\Граждане.csv
    python parse_egisso.py --all
    python parse_egisso.py --include-zip
"""
from __future__ import annotations

import argparse
import csv
import datetime as dt
import io
import re
import sys
import warnings
import zipfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import BinaryIO, Iterator

import openpyxl

warnings.filterwarnings("ignore", message=".*Data Validation extension.*")

# 1-based номера столбцов на листе.
COL_SNILS = 5
COL_FAMILY = 6
COL_NAME = 7
COL_PATRONYMIC = 8
COL_BIRTH = 10

HEADER_EN = {
    COL_SNILS: "snils_recip",
    COL_FAMILY: "familyname_recip",
    COL_NAME: "name_recip",
    COL_PATRONYMIC: "patronymic_recip",
    COL_BIRTH: "birthdate_recip",
}
HEADER_RU = {
    COL_SNILS: "снилс",
    COL_FAMILY: "фамилия",
    COL_NAME: "имя",
    COL_PATRONYMIC: "отчество",
    COL_BIRTH: "дата рождения",
}

DATE_FORMATS = (
    "%d.%m.%Y",
    "%d.%m.%y",
    "%Y-%m-%d",
    "%d/%m/%Y",
    "%d-%m-%Y",
    "%Y/%m/%d",
)

# Настоящие данные занимают первые сотни строк; дальше Excel тянет
# пустые форматированные строки до ~31 000. Останавливаемся после
# длинного хвоста пустых строк, чтобы не читать их впустую.
EMPTY_RUN_LIMIT = 1000

CSV_HEADER = ["СНИЛС", "Фамилия", "Имя", "Отчество", "Дата рождения"]


@dataclass
class Source:
    label: str
    date: dt.date
    path: Path | None = None
    zip_path: Path | None = None
    member: str | None = None

    def open_workbook(self):
        if self.path is not None:
            return openpyxl.load_workbook(
                self.path, read_only=True, data_only=True
            )
        assert self.zip_path is not None and self.member is not None
        with zipfile.ZipFile(self.zip_path) as zf:
            data = zf.read(self.member)
        # openpyxl держит ссылку на BytesIO до close();
        # сборщик мусора освободит буфер после wb.close().
        return openpyxl.load_workbook(
            io.BytesIO(data), read_only=True, data_only=True
        )


@dataclass
class Stats:
    files_total: int = 0
    files_ok: int = 0
    files_skipped: int = 0
    records: int = 0
    duplicates: int = 0
    missing_snils: int = 0
    bad_snils: int = 0
    missing_family: int = 0
    missing_name: int = 0
    missing_patronymic: int = 0
    missing_birth: int = 0
    bad_birth: int = 0


def pad_row(row, size: int = 10) -> tuple:
    row = tuple(row)
    if len(row) < size:
        row += (None,) * (size - len(row))
    return row


def is_blank(value) -> bool:
    return value is None or (isinstance(value, str) and not value.strip())


def norm_header(value) -> str:
    if value is None:
        return ""
    return re.sub(r"\s+", " ", str(value)).strip().casefold()


def snils_digits(value) -> str:
    """Цифры СНИЛС без дополнения ведущими нулями."""
    if value is None or isinstance(value, bool):
        return ""
    if isinstance(value, (int, float)):
        return str(int(value))
    return re.sub(r"\D", "", str(value))


def clean_snils(value) -> str:
    """Оставить в СНИЛС только цифры, сохранив ведущие нули."""
    digits = snils_digits(value)
    if len(digits) == 10:
        # Excel иногда теряет ведущий ноль, если ячейка стала числом.
        digits = "0" + digits
    return digits


def clean_name(value) -> str:
    """Убрать пробелы и любые знаки, кроме букв и дефиса."""
    if value is None:
        return ""
    return "".join(ch for ch in str(value) if ch.isalpha() or ch == "-")


def parse_date(value) -> dt.date | None:
    if isinstance(value, dt.datetime):
        return value.date()
    if isinstance(value, dt.date):
        return value
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, (int, float)):
        # Серийный номер Excel (1900-я система дат).
        try:
            return dt.date(1899, 12, 30) + dt.timedelta(days=float(value))
        except (OverflowError, ValueError):
            return None

    text = str(value).replace("\u00a0", " ").strip()
    if not text:
        return None

    candidates = [text]
    if "T" in text:
        candidates.append(text.split("T", 1)[0])
    if " " in text:
        candidates.append(text.split(None, 1)[0])

    for candidate in candidates:
        for fmt in DATE_FORMATS:
            try:
                return dt.datetime.strptime(candidate, fmt).date()
            except ValueError:
                pass

    match = re.fullmatch(r"(\d{1,2})[./-](\d{1,2})[./-](\d{2,4})", candidates[-1])
    if match:
        day, month, year = (int(part) for part in match.groups())
        if year < 100:
            year += 2000 if year < 69 else 1900
        try:
            return dt.date(year, month, day)
        except ValueError:
            return None
    return None


def detect_header_row(ws) -> int | None:
    max_row = min(15, ws.max_row or 0)
    if max_row < 1:
        return None
    for row_number, row in enumerate(
        ws.iter_rows(min_row=1, max_row=max_row, values_only=True), 1
    ):
        row = pad_row(row)
        cells = {column: norm_header(row[column - 1]) for column in HEADER_EN}
        if all(cells[column] == title for column, title in HEADER_EN.items()):
            return row_number
        if all(cells[column] == title for column, title in HEADER_RU.items()):
            return row_number
    return None


def looks_like_data(row) -> bool:
    row = pad_row(row)
    if len(snils_digits(row[COL_SNILS - 1])) >= 10:
        return True
    rec_type = norm_header(row[0])
    if rec_type in ("fact", "reason"):
        return any(
            not is_blank(row[column - 1])
            for column in (COL_SNILS, COL_FAMILY, COL_NAME, COL_PATRONYMIC, COL_BIRTH)
        )
    return False


def detect_data_start(ws, header_row: int) -> int:
    end_row = min(header_row + 20, ws.max_row or header_row)
    for row_number, row in enumerate(
        ws.iter_rows(min_row=header_row + 1, max_row=end_row, values_only=True),
        header_row + 1,
    ):
        if looks_like_data(row):
            return row_number
    # По описанию данные всегда с 6-й строки.
    return max(6, header_row + 1)


def find_data_sheet(wb) -> tuple[object, int] | tuple[None, None]:
    def try_sheet(ws):
        header_row = detect_header_row(ws)
        if header_row is not None:
            return ws, header_row
        # Резерв: структура известна, данные с 6-й строки.
        try:
            row = next(ws.iter_rows(min_row=6, max_row=6, values_only=True), None)
        except Exception:
            row = None
        if row is not None and looks_like_data(row):
            return ws, 2
        return None, None

    if "List1" in wb.sheetnames:
        found = try_sheet(wb["List1"])
        if found[0] is not None:
            return found

    for ws in wb.worksheets:
        if ws.title == "List1":
            continue
        found = try_sheet(ws)
        if found[0] is not None:
            return found
    return None, None


def iter_data_rows(ws, start_row: int) -> Iterator[tuple]:
    empty_run = 0
    for row in ws.iter_rows(min_row=start_row, max_row=ws.max_row, values_only=True):
        row = pad_row(row)
        snils, family, name, patronymic, birth = (
            row[COL_SNILS - 1],
            row[COL_FAMILY - 1],
            row[COL_NAME - 1],
            row[COL_PATRONYMIC - 1],
            row[COL_BIRTH - 1],
        )
        if all(is_blank(v) for v in (snils, family, name, patronymic, birth)):
            empty_run += 1
            if empty_run >= EMPTY_RUN_LIMIT:
                break
            continue
        empty_run = 0
        yield snils, family, name, patronymic, birth


def date_from_label(label: str) -> dt.date | None:
    dates: list[dt.date] = []
    for day, month, year in re.findall(
        r"(\d{1,2})[.\-](\d{1,2})[.\-](\d{4})", label
    ):
        try:
            dates.append(dt.date(int(year), int(month), int(day)))
        except ValueError:
            pass
    for year, month, day in re.findall(r"(\d{4})-(\d{2})-(\d{2})", label):
        try:
            dates.append(dt.date(int(year), int(month), int(day)))
        except ValueError:
            pass
    return max(dates) if dates else None


def discover_sources(root: Path, include_zip: bool) -> list[Source]:
    sources: list[Source] = []
    for path in root.rglob("*"):
        if not path.is_file():
            continue
        suffix = path.suffix.lower()
        if suffix == ".xlsm" and not path.name.startswith("~$"):
            label = path.relative_to(root).as_posix()
            date = date_from_label(label)
            if date is None:
                date = dt.date.fromtimestamp(path.stat().st_mtime)
            sources.append(Source(label=label, date=date, path=path))

    if include_zip:
        for zip_path in sorted(root.rglob("*.zip")):
            if not zip_path.is_file():
                continue
            try:
                with zipfile.ZipFile(zip_path) as zf:
                    for info in zf.infolist():
                        member = info.filename
                        base = member.rsplit("/", 1)[-1]
                        if not member.lower().endswith(".xlsm"):
                            continue
                        if base.startswith("~$"):
                            continue
                        label = (
                            f"{zip_path.relative_to(root).as_posix()}::{member}"
                        )
                        date = date_from_label(member)
                        if date is None:
                            try:
                                date = dt.date(*info.date_time[:3])
                            except (TypeError, ValueError):
                                date = dt.date.min
                        sources.append(
                            Source(
                                label=label,
                                date=date,
                                zip_path=zip_path,
                                member=member,
                            )
                        )
            except (zipfile.BadZipFile, OSError) as exc:
                print(f"[пропуск] архив {zip_path.name}: {exc}", file=sys.stderr)

    # Старые файлы обрабатываются первыми: при слиянии побеждает
    # запись из более свежего файла.
    sources.sort(key=lambda source: (source.date, source.label))
    return sources


def person_key(
    snils: str, family: str, name: str, patronymic: str, birth: str
) -> tuple:
    if len(snils) == 11:
        return ("snils", snils)
    return ("fio", family, name, patronymic, birth)


def merge_record(old: list[str], new: list[str]) -> None:
    """Более свежие непустые поля заменяют старые, пустые не затирают."""
    for index in range(5):
        if new[index]:
            old[index] = new[index]


def process_source(
    source: Source,
    records: dict[tuple, list[str]],
    all_rows: list[list[str]] | None,
    stats: Stats,
) -> None:
    workbook = None
    try:
        workbook = source.open_workbook()
        ws, header_row = find_data_sheet(workbook)
        if ws is None:
            print(f"[пропуск] {source.label}: лист с данными не найден", file=sys.stderr)
            stats.files_skipped += 1
            return

        start_row = detect_data_start(ws, header_row)
        count = 0
        for raw_snils, raw_family, raw_name, raw_patronymic, raw_birth in iter_data_rows(
            ws, start_row
        ):
            snils = clean_snils(raw_snils)
            family = clean_name(raw_family)
            name = clean_name(raw_name)
            patronymic = clean_name(raw_patronymic)

            if is_blank(raw_birth):
                birth = ""
                stats.missing_birth += 1
            else:
                parsed = parse_date(raw_birth)
                if parsed is None:
                    birth = ""
                    stats.bad_birth += 1
                else:
                    birth = parsed.isoformat()

            if not snils:
                stats.missing_snils += 1
            elif len(snils) != 11:
                stats.bad_snils += 1
            if not family:
                stats.missing_family += 1
            if not name:
                stats.missing_name += 1
            if not patronymic:
                stats.missing_patronymic += 1

            record = [snils, family, name, patronymic, birth]
            stats.records += 1
            count += 1

            if all_rows is not None:
                all_rows.append(record)
                continue

            key = person_key(snils, family, name, patronymic, birth)
            existing = records.get(key)
            if existing is None:
                records[key] = record
            else:
                stats.duplicates += 1
                merge_record(existing, record)

        stats.files_ok += 1
        print(f"[{stats.files_ok}/{stats.files_total}] {source.label}: {count} записей")
    except Exception as exc:  # noqa: BLE001 - один битый файл не должен рвать весь сбор
        print(f"[пропуск] {source.label}: {type(exc).__name__}: {exc}", file=sys.stderr)
        stats.files_skipped += 1
    finally:
        if workbook is not None:
            workbook.close()


def write_csv(
    output: Path, rows: list[list[str]], with_bom: bool = True
) -> None:
    encoding = "utf-8-sig" if with_bom else "utf-8"
    with output.open("w", encoding=encoding, newline="") as file:
        writer = csv.writer(
            file,
            delimiter=";",
            lineterminator="\r\n",
            quoting=csv.QUOTE_MINIMAL,
        )
        writer.writerow(CSV_HEADER)
        writer.writerows(rows)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    script_dir = Path(__file__).resolve().parent
    default_root = script_dir / "Архив"
    if not default_root.is_dir():
        default_root = Path(r"D:\ЕГИССО\Архив")
    default_output = script_dir / "Граждане.csv"

    parser = argparse.ArgumentParser(
        description="Собрать граждан из XLSM-выгрузок ЕГИССО в CSV."
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=default_root,
        help=f"каталог с XLSM (по умолчанию: {default_root})",
    )
    parser.add_argument(
        "-o",
        "--out",
        type=Path,
        default=default_output,
        help=f"выходной CSV (по умолчанию: {default_output})",
    )
    parser.add_argument(
        "--all",
        action="store_true",
        help="сохранить все строки, без объединения дубликатов по СНИЛС",
    )
    parser.add_argument(
        "--include-zip",
        action="store_true",
        help="дополнительно читать XLSM внутри ZIP-архивов",
    )
    parser.add_argument(
        "--no-bom",
        action="store_true",
        help="не добавлять BOM в UTF-8 (обычно BOM нужен Excel)",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    try:
        sys.stdout.reconfigure(errors="replace")
        sys.stderr.reconfigure(errors="replace")
    except Exception:
        pass

    args = parse_args(argv)
    root: Path = args.root
    output: Path = args.out

    if not root.is_dir():
        print(f"Каталог не найден: {root}", file=sys.stderr)
        return 2

    sources = discover_sources(root, args.include_zip)
    if not sources:
        print(f"В {root} не найдено файлов XLSM.", file=sys.stderr)
        return 1

    stats = Stats(files_total=len(sources))
    records: dict[tuple, list[str]] = {}
    all_rows: list[list[str]] | None = [] if args.all else None

    print(f"Файлов к обработке: {len(sources)}")
    for source in sources:
        process_source(source, records, all_rows, stats)

    if stats.records == 0:
        print("Не прочитано ни одной записи; CSV не создан.", file=sys.stderr)
        return 1

    if all_rows is not None:
        rows = all_rows
    else:
        rows = sorted(
            records.values(),
            key=lambda record: (
                0 if record[0] else 1,
                record[0],
                record[4],
                record[1],
                record[2],
                record[3],
            ),
        )

    output.parent.mkdir(parents=True, exist_ok=True)
    write_csv(output, rows, with_bom=not args.no_bom)

    print()
    print(f"Файлов обработано: {stats.files_ok}, пропущено: {stats.files_skipped}")
    print(f"Записей прочитано: {stats.records}")
    if all_rows is None:
        print(
            f"Уникальных граждан: {len(rows)} "
            f"(объединено дублей: {stats.duplicates})"
        )
    else:
        print(f"Строк в CSV: {len(rows)} (режим --all)")
    print(
        "Пустые/некорректные поля: "
        f"СНИЛС {stats.missing_snils + stats.bad_snils}, "
        f"фамилия {stats.missing_family}, "
        f"имя {stats.missing_name}, "
        f"отчество {stats.missing_patronymic}, "
        f"дата рождения {stats.missing_birth + stats.bad_birth}"
    )
    print(f"CSV: {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())