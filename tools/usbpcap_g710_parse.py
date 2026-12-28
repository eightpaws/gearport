#!/usr/bin/env python3
"""WP5 (72h-E-w4c) · tools/usbpcap_g710_parse.py.

Разбор .pcap-файла USBPcap (DLT 249) и извлечение отчётов G710+
(046d:c24d) в markdown-таблицу.

Основание:
- docs/specs/g710-usbpcap-plan.md (план USBPcap, WP5);
- docs/specs/g710-hidpp10-ids.md (реестр отчётов, § 2);
- docs/specs/g710-protocol.md (§ 3-6).

Формат .pcap (libpcap):
- 24-байтовый глобальный заголовок: magic LE 0xa1b2c3d4
  (или 0xa1b23c4d для наносекунд; BE-варианты тоже принимаются),
  затем версия, сейчас, sigfigs, snaplen, network;
- network = 249 (DLT_USBPCAP);
- на каждый пакет: 16-байтовый record-header (ts_sec, ts_usec,
  incl_len, orig_len) и сам пакет.

Формат пакета USBPcap (http://desowin.org/usbpcap/captureformat.html):
- 27-байтовый заголовок: u16 headerLen, u64 IRP, u32 USBD_STATUS,
  u16 URB function, u8 info, u16 bus, u16 device (адрес устройства),
  u8 endpoint (бит 7 = направление, 1 = IN), u8 transfer
  (0=ISO, 1=INT, 2=CTRL, 3=BULK), u32 dataLength;
- затем данные передачи длиной dataLength.

Отчёты G710+ (g710-hidpp10-ids.md § 2; все правила - [гипотеза]
до живого захвата):
- репорт 3 (INT, 4 байта): 0x01..0x06 - G1..G6, 0x11..0x13 - M1..M3,
  0x21 - запись макроса (M-R);
- репорт 1 - NKRO, репорт 2 - Consumer: справочно, без декода;
- 0x0305 (INT-репорт 5, 7 байт): 05 [mode] 19 49 51 ff ff;
  в реестре перечислено 8 токенов - опечатка, длина - 7;
- фича 6 (LED): значение >> 4 - ниббл состояния;
- фича 8 (подсветка): GET всегда отдаёт дефолт (пометка);
- фича 9 (маппинг): 2 байта/клавишу; 13 нулевых байт - зеркало Off.

Адрес DUT: --device, либо поиск дескриптора устройства (bLength=0x12,
bDescriptorType=0x01, VID на смещении 8/9, PID 10/11) среди
IN-пакетов (сценарий A, --inject-descriptors), иначе - предупреждение
и глобальный скан INT/CTRL.

Режим сборки фикстуры (--fixture): из INT-репортов DUT строится
документ records.json (schema 1: specimen g710-001, cases[].steps[]
с report/payload/expect), совместимый с tools/differential_runner.py
и QA-реплеем; для каждого payload выводится expect-тип
(g-key/m-key/record-start/leds/backlight/gkey-mapping/mirror-disabled/
game-mode). Не-INT и справочные репорты 1/2 (NKRO/Consumer) -
пропускаются; неизвестный код или длина - ошибка сборки (код 3),
а не молчаливый пропуск. Если --fixture указывает на уже
закоммиченный фикс, не перезаписывай его без явного намерения.

Только чтение и локальный разбор; USB-устройство, драйвер и
команды USBPcap не трогаются.
"""

from __future__ import annotations

import argparse
import json
import struct
import sys
from pathlib import Path

__all__ = [
    "DLT_USBPCAP",
    "LIBPCAP_MAGIC",
    "PCAP_NANOSEC_MAGIC",
    "USBPCAP_HEADER_LEN",
    "G710_VID",
    "G710_PID",
    "HEADER_STRUCT",
    "RECORD_STRUCT",
    "FIXTURE_SPECIMEN",
    "PcapError",
    "PcapHeaderError",
    "PcapTruncatedError",
    "FixtureBuildError",
    "parse_global_header",
    "parse_usbpcap_header",
    "iter_packets",
    "find_device_address",
    "resolve_dut_address",
    "report3_decode",
    "decode_frame_0305",
    "decode_feature6",
    "decode_feature8",
    "decode_feature9",
    "classify_package",
    "extract_reports",
    "expect_for_report",
    "build_fixture",
    "reports_to_markdown",
    "main",
]

# --- константы протокола -----------------------------------------------------

DLT_USBPCAP = 249
LIBPCAP_MAGIC = 0xA1B2C3D4
PCAP_NANOSEC_MAGIC = 0xA1B23C4D

USBPCAP_HEADER_LEN = 27
G710_VID = 0x046D
G710_PID = 0xC24D

# Идентичность фикстуры (fixtures/raw-hid/<specimen>/records.json).
FIXTURE_SPECIMEN = "g710-001"

RECORD3_LEN = 4
GAME_MODE_LEN = 7

# 27-байтный USBPcap-заголовок, LE (см. модульный докстар).
HEADER_STRUCT = struct.Struct("<HQIHBHHBBI")  # 27 B: 10 полей, без B*3
RECORD_STRUCT = struct.Struct("<IIII")  # 16 Б, record-header
GLOBAL_STRUCT = struct.Struct("<HHiIII")  # 20 Б после magic

# --- ошибки ------------------------------------------------------------------


class PcapError(ValueError):
    """Базовая ошибка разбора .pcap."""


class PcapHeaderError(PcapError):
    """Не-USBPcap .pcap или повреждённый заголовок."""


class PcapTruncatedError(PcapError):
    """Обрезанный файл захвата."""


class FixtureBuildError(PcapError):
    """В захвате нет пригодного INT-репорта DUT для сборки фикстуры."""


# --- глобальный заголовок ----------------------------------------------------


def parse_global_header(data: bytes) -> dict:
    """24-байтовый глобальный заголовок .pcap (LE и BE, мкс и нс)."""
    if len(data) < 24:
        raise PcapTruncatedError("файл короче 24 байт - не .pcap")
    magic_le = struct.unpack("<I", data[:4])[0]
    magic_be = struct.unpack(">I", data[:4])[0]
    endian = "<"
    nano = False
    if magic_le == LIBPCAP_MAGIC:
        pass
    elif magic_le == PCAP_NANOSEC_MAGIC:
        nano = True
    elif magic_be == LIBPCAP_MAGIC:
        endian = ">"
    elif magic_be == PCAP_NANOSEC_MAGIC:
        endian = ">"
        nano = True
    else:
        raise PcapHeaderError(f"неизвестная магия .pcap: {data[:4].hex()}")
    endian_struct = {">": ">HHiIII", "<": "<HHiIII"}[endian]
    vmajor, vminor, _tz, _sig, snaplen, network = struct.Struct(
        endian_struct
    ).unpack(data[4:24])
    if network != DLT_USBPCAP:
        raise PcapHeaderError(
            f"network={network} != {DLT_USBPCAP}: это не захват USBPcap"
        )
    return {
        "version": (vmajor, vminor),
        "endian": endian,
        "nano": nano,
        "snaplen": snaplen,
        "network": network,
        "sigfigs": _sig,
        "thiszone": _tz,
    }


# --- пакет USBPcap -----------------------------------------------------------


def parse_usbpcap_header(data: bytes) -> dict:
    """27-байтовый USBPcap-заголовок + ссылка на тело пакета."""
    if len(data) < USBPCAP_HEADER_LEN:
        raise PcapTruncatedError("пакет короче 27-байтового заголовка")
    (
        header_len,
        irp_id,
        status,
        function,
        info,
        bus,
        device,
        endpoint,
        transfer,
        data_len,
    ) = HEADER_STRUCT.unpack(data[:USBPCAP_HEADER_LEN])
    if header_len < USBPCAP_HEADER_LEN:
        raise PcapHeaderError(f"headerLen {header_len} < {USBPCAP_HEADER_LEN}")
    end = header_len + data_len
    payload = data[USBPCAP_HEADER_LEN:end] if end <= len(data) else data[
        USBPCAP_HEADER_LEN:
    ]
    return {
        "header_len": header_len,
        "irp_id": irp_id,
        "status": status,
        "function": function,
        "info": info,
        "bus": bus,
        "device": device,
        "endpoint": endpoint,
        "transfer": transfer,
        "data_len": data_len,
        "payload": payload,
        "direction": "IN" if endpoint & 0x80 else "OUT",
    }


def iter_packets(data: bytes):
    """(ts, пакет, orig_len) по записям .pcap; сеть обязана быть 249."""
    header = parse_global_header(data)
    if header["network"] != DLT_USBPCAP:
        raise PcapHeaderError(
            f"network={header['network']} != {DLT_USBPCAP}: "
            "это не захват USBPcap"
        )
    off = 24
    n = len(data)
    scale = 1_000_000_000 if header["nano"] else 1_000_000
    record_struct = struct.Struct(header["endian"] + "IIII")
    while off + 16 <= n:
        ts_sec, ts_usec, incl_len, orig_len = record_struct.unpack(
            data[off : off + 16]
        )
        off += 16
        if off + incl_len > n:
            return  # обрезанный хвост - молча стоп
        body = data[off : off + incl_len]
        off += incl_len
        packet = parse_usbpcap_header(body)
        yield ts_sec + ts_usec / scale, packet, orig_len


# --- адрес DUT ---------------------------------------------------------------


def find_device_address(packets, vid: int = G710_VID, pid: int = G710_PID):
    """Адрес DUT по дескриптору устройства в захвате, иначе None.

    Дескриптор устройства: 0x12/0x01, VID - смещение 8/9, PID - 10/11
    (g710-usbpcap-plan.md § 5, сценарий A).
    """
    for _ts, pkt, _ in packets:
        data = pkt["payload"]
        if len(data) < 18 or data[0] != 0x12 or data[1] != 0x01:
            continue
        got_vid = struct.unpack("<H", data[8:10])[0]
        got_pid = struct.unpack("<H", data[10:12])[0]
        if got_vid == vid and got_pid == pid:
            return pkt["device"]
    return None


def resolve_dut_address(packets, address=None):
    """Адрес DUT: --device, иначе дескриптор."""
    if address is not None:
        return int(address)
    return find_device_address(packets)


# --- декод отчётов ([гипотеза], g710-hidpp10-ids.md § 2) ---------------------


def report3_decode(payload: bytes) -> str:
    """Reпорт 3: 4 байта; код: G1-G6 / M1-M3 / M-R."""
    if len(payload) != RECORD3_LEN:
        return f"репорт 3: неверная длина {len(payload)} (нужно {RECORD3_LEN})"
    code = payload[0]
    if code == 0x21:
        return "M-R (KEY_MACRO_RECORD_START)"
    if 0x01 <= code <= 0x06:
        return f"G{code} (KEY_MACRO{code})"
    if 0x11 <= code <= 0x13:
        mnum = code - 0x10
        return f"M{mnum} (KEY_MACRO_PRESET{mnum})"
    return f"репорт 3: неизвестный код 0x{code:02x}"


def decode_frame_0305(payload: bytes) -> str:
    """0x0305: 05 [mode] 19 49 51 ff ff, 7 байт (опечатка в реестре
    - 8 токенов; длину фиксирует g710-protocol.md § 6)."""
    if len(payload) != GAME_MODE_LEN:
        return (
            f"0x0305: неверная длина {len(payload)} "
            f"(нужно {GAME_MODE_LEN})"
        )
    if payload[0] != 0x05 or payload[2] != 0x19:
        return f"0x0305: неизвестный префикс {payload[:3].hex()}"
    if payload[3:] != b"\x49\x51\xff\xff":
        return f"0x0305: неизвестный хвост {payload[3:].hex()}"
    state = "ВКЛ" if payload[1] else "ВЫКЛ"
    return f"игровой режим: {state} (0x{payload[1]:02x})"


def decode_feature6(payload: bytes) -> str:
    """Фича 6 (LED): значение >> 4."""
    if not payload:
        return "фича 6: пустые данные"
    value = payload[0]
    return (
        f"LED M1-M3/M-R: 0x{value:02x} "
        f"(низу = 0x{(value >> 4) & 0x0F:01x})"
    )


def decode_feature8(payload: bytes) -> str:
    """Фича 8 (подсветка): GET 8 всегда отдаёт дефолт (пометка)."""
    if not payload:
        return "фича 8: пустые данные"
    return f"яркость: 0x{payload[0]:02x} (в GET-ответах - дефолт)"


def decode_feature9(payload: bytes) -> str:
    """Фича 9 (маппинг): 2 Б/клавишу; 13 x 00 - зеркало Off."""
    if payload == b"\x00" * 13:
        return "зеркалирование G-клавиш: ОТКЛ (13 x 0x00)"
    if len(payload) % 2:
        return (
            f"фича 9: нечётная длина {len(payload)} "
            "(нужно 2 Б/клавишу)"
        )
    pairs = [
        f"{payload[i]:02x}{payload[i + 1]:02x}"
        for i in range(0, len(payload), 2)
    ]
    return f"маппинг G-клавиш: {len(pairs)} клавиш ({', '.join(pairs)})"


def _decode_feature_by_wvalue(wvalue: int, payload: bytes) -> str:
    if wvalue == 0x0306:
        return decode_feature6(payload)
    if wvalue == 0x0308:
        return decode_feature8(payload)
    if wvalue == 0x0309:
        return decode_feature9(payload)
    if wvalue == 0x0305:
        return decode_frame_0305(payload)
    return f"неизвестный wValue 0x{wvalue:04x}"


def classify_package(pkt: dict) -> tuple[str, str]:
    """(название, декод) по одному INT/CTRL-пакету."""
    payload = pkt["payload"]
    if not payload:
        return "пустой пакет", ""
    if pkt["transfer"] == 1:  # INT - HID-репорт
        report_id = payload[0]
        body = payload[1:]
        if report_id == 3:
            return "репорт 3", report3_decode(body)
        if report_id == 5:
            return "0x0305", decode_frame_0305(payload)
        if report_id == 1:
            return "репорт 1 (NKRO)", f"справочно: {len(payload)} Б"
        if report_id == 2:
            return "репорт 2 (Consumer)", f"справочно: {len(payload)} Б"
        return f"репорт {report_id}", "([гипотеза] не описан)"
    # дескриптор устройства - справочный кадр (сценарий A)
    if payload[:2] == b"\x12\x01":
        return "дескриптор", "(0x12/0x01, справочно)"
    # CTRL: фичи ходят через GET/SET_REPORT (0x01/0x09) c
    # wValue 0x0306/0x0308/0x0309/0x0305; SETUP-пакет ищем по
    # содержимому (малые вложения 0x03XX).
    for wvalue in (0x0306, 0x0308, 0x0309, 0x0305):
        wb = struct.pack("<H", wvalue)
        pos = payload.find(wb)
        if pos >= 0:
            data = payload[pos + 2 :]
            if wvalue == 0x0305:
                # вода 0x0305 - сам фрейм
                data = payload[pos + 2 :][:GAME_MODE_LEN]
            return f"CTRL фича 0x{wvalue:04x}", _decode_feature_by_wvalue(
                wvalue, data
            )
    return "CTRL", f"({len(payload)} Б, wValue не распознан)"


# --- извлечение --------------------------------------------------------------


def extract_reports(packets, dut_address=None):
    """Записи отчётов DUT из пакетов (список dict)."""
    if dut_address is None:
        dut_address = find_device_address(packets)
        if dut_address is None:
            print(
                "предупреждение: дескриптор 046d:c24d в захвате не найден; "
                "беру все INT/CTRL-пакеты (укажи --device)",
                file=sys.stderr,
            )
    records = []
    for ts, pkt, _ in packets:
        if dut_address is not None and pkt["device"] != dut_address:
            continue
        if pkt["transfer"] not in (1, 2):  # INT, CTRL
            continue
        name, decoded = classify_package(pkt)
        records.append(
            {
                "ts": ts,
                "device": pkt["device"],
                "endpoint": pkt["endpoint"],
                "direction": pkt["direction"],
                "transfer": "INT" if pkt["transfer"] == 1 else "CTRL",
                "report": name,
                "decoded": decoded,
                "payload_hex": pkt["payload"].hex(),
            }
        )
    return records


# --- сборка фикстуры records.json ---------------------------------------------


def expect_for_report(report: int, payload: bytes) -> dict:
    """Ожидание (schema `expect`) по INT-репорту DUT.

    Типы совпадают с QA-реплеем (`g710_replay.rs`):
    3 -> g-key/m-key/record-start, 5 -> game-mode, 6 -> leds,
    8 -> backlight, 9 -> gkey-mapping/mirror-disabled.
    Невозможный код/длина - `FixtureBuildError` (падение), а не
    «неизвестный» тип.
    """
    if report == 3:
        if len(payload) != RECORD3_LEN:
            raise FixtureBuildError(
                f"репорт 3: длина {len(payload)} != {RECORD3_LEN}"
            )
        code = payload[0]
        if 0x01 <= code <= 0x06:
            return {"kind": "g-key", "index": code}
        if 0x11 <= code <= 0x13:
            return {"kind": "m-key", "index": code - 0x10}
        if code == 0x21:
            return {"kind": "record-start"}
        raise FixtureBuildError(
            f"репорт 3: неизвестный код 0x{code:02x}"
        )
    if report == 5:
        if len(payload) != GAME_MODE_LEN:
            raise FixtureBuildError(
                f"репорт 5: длина {len(payload)} != {GAME_MODE_LEN}"
            )
        if payload[0] != 0x05 or payload[2] != 0x19:
            raise FixtureBuildError(
                f"репорт 5: неизвестный префикс {payload[:3].hex()}"
            )
        if payload[3:] != b"\x49\x51\xff\xff":
            raise FixtureBuildError(
                f"репорт 5: неизвестный хвост {payload[3:].hex()}"
            )
        return {"kind": "game-mode", "on": bool(payload[1])}
    if report == 6:
        if len(payload) != 1:
            raise FixtureBuildError(
                f"репорт 6: длина {len(payload)} != 1"
            )
        return {"kind": "leds", "bits": (payload[0] >> 4) & 0x0F}
    if report == 8:
        if len(payload) != 1:
            raise FixtureBuildError(
                f"репорт 8: длина {len(payload)} != 1"
            )
        return {"kind": "backlight", "brightness": payload[0]}
    if report == 9:
        if payload == b"\x00" * 13:
            return {"kind": "mirror-disabled"}
        if len(payload) == 12:
            usages = [struct.unpack("<H", payload[i:i + 2])[0]
                      for i in range(0, 12, 2)]
            return {"kind": "gkey-mapping", "usages": usages}
        raise FixtureBuildError(
            f"репорт 9: длина {len(payload)} не 12 (mapping) "
            "и не 13 (зеркало Off)"
        )
    raise FixtureBuildError(f"репорт {report}: не поддерживается сборщиком")


def _feature_data(CTRL_PAYLOAD: bytes, wvalue: int) -> bytes | None:
    """Данные фичи из CTRL-пакета по wValue (та же эвристика,
    что в `classify_package`), либо None."""
    wb = struct.pack("<H", wvalue)
    pos = CTRL_PAYLOAD.find(wb)
    if pos < 0:
        return None
    return CTRL_PAYLOAD[pos + 2:]


# wValue -> (id репорта фикстуры, минимальная длина данных)
_CTRL_FEATURES = {
    0x0306: (6, 1),
    0x0308: (8, 1),
    0x0309: (9, 12),
    0x0305: (5, 7),
}


def _steps_from_dut_packets(packets, dut_address):
    """Шаги фикстуры из INT/CTRL-пакетов DUT (порядок захвата).

    Payload-соглашение - как в `g710_replay.rs`:
    - репорт 3: тело (4 байта, без id);
    - репорт 5: полный кадр 7 байт с `0x05` первым байтом;
    - фичи 6/8: один байт из CTRL-данных после wValue;
    - фича 9: 12 или 13 байт из CTRL-данных.
    """
    steps = []
    for _ts, pkt, _ in packets:
        if pkt["device"] != dut_address:
            continue
        payload = pkt["payload"]
        if not payload:
            continue
        if pkt["transfer"] == 1:  # INT - сырые репорты
            report = payload[0]
            if report in (1, 2):
                continue  # NKRO/Consumer - справочно, не сырые
            if report not in (3, 5):
                raise FixtureBuildError(
                    f"INT-репорт {report}: не описан в фикстур-схеме"
                )
            body = payload[1:] if report == 3 else payload
            steps.append(
                {
                    "report": report,
                    "payload": body.hex(),
                    "expect": expect_for_report(report, body),
                }
            )
            continue
        # CTRL: фичи поиску по wValue в теле пакета
        for wvalue, (report, min_len) in _CTRL_FEATURES.items():
            data = _feature_data(payload, wvalue)
            if data is None:
                continue
            if len(data) < min_len:
                raise FixtureBuildError(
                    f"CTRL фича 0x{wvalue:04x}: данных {len(data)} Б "
                    f"< {min_len} Б"
                )
            if report == 9:
                data = data[:13]
            elif report == 5:
                data = data[:7]
            else:
                data = data[:1]
            steps.append(
                {
                    "report": report,
                    "payload": data.hex(),
                    "expect": expect_for_report(report, data),
                }
            )
            break
    return steps


def build_fixture(packets, dut_address=None, source: str = "") -> dict:
    """Документ records.json (schema 1) из пакетов захвата."""
    if dut_address is None:
        dut_address = find_device_address(packets)
        if dut_address is None:
            raise FixtureBuildError(
                "дескриптор 046d:c24d в захвате не найден; нужен "
                "--inject-descriptors при захвате или --device"
            )
    steps = _steps_from_dut_packets(packets, dut_address)
    if not steps:
        raise FixtureBuildError(
            f"нет пригодных репортов DUT (адрес {dut_address}) для фикстуры"
        )
    return {
        "schema_version": 1,
        "specimen": FIXTURE_SPECIMEN,
        "note": (
            "Собрано usbpcap_g710_parse.py --fixture из USBPcap-захвата "
            f"{source or 'pcap'}; правила декода - [гипотеза] до "
            "подтверждения живым захватом."
        ),
        "source": [source] if source else [],
        "cases": [
            {
                "name": "capture",
                "description": "Последовательность отчётов/фич DUT "
                "из захвата, в порядке пакетов.",
                "steps": steps,
            }
        ],
    }


# --- markdown -----------------------------------------------------------------


def reports_to_markdown(records: list, source: str = "") -> str:
    """Markdown-таблица отчётов."""
    lines = [
        "# G710+ (046d:c24d): отчёты из USBPcap-захвата",
        "",
        f"Источник: {source or 'pcap'}",
        "",
        "| # | ts (сек) | Адрес | EP | напр. | передача | репорт | декод |",
        "|---|----------|-------|----|-------|----------|--------|-------|",
    ]
    for i, r in enumerate(records, 1):
        lines.append(
            f"| {i} | {r['ts']:.6f} | 0x{r['device']:02x} | "
            f"0x{r['endpoint']:02x} | {r['direction']} | {r['transfer']} | "
            f"{r['report']} | {r['decoded']} |"
        )
    lines += [
        "",
        f"Всего записей: {len(records)}.",
        "",
        "Декод - по g710-hidpp10-ids.md § 2 и g710-protocol.md § 4-6; "
        "все правила [гипотеза] до живого захвата.",
    ]
    return "\n".join(lines) + "\n"


# --- CLI ----------------------------------------------------------------------


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(
        description=(
            "Разбор USBPcap-захвата G710+ (046d:c24d): "
            "отчёты -> markdown."
        )
    )
    ap.add_argument("pcap", help="путь к .pcap (USBPcap, DLT 249)")
    ap.add_argument(
        "--device",
        type=lambda s: int(s, 0),
        default=None,
        help="адрес DUT (usb.device_address); по умолчанию - поиск "
        "по дескриптору в захвате",
    )
    ap.add_argument(
        "--json", action="store_true", help="JSON вместо markdown"
    )
    ap.add_argument(
        "--fixture",
        metavar="PATH",
        default=None,
        help="собрать records.json (schema 1) и записать в PATH; "
        "по умолчанию выход - markdown/JSON отчёта",
    )
    ap.add_argument(
        "--force",
        action="store_true",
        help="разрешить перезапись существующего файла в --fixture "
        "(по умолчанию отказ, если файл уже есть)",
    )
    args = ap.parse_args(argv)
    if args.fixture is not None:
        dest = Path(args.fixture)
        if dest.exists() and not args.force:
            print(
                f"ошибка: {dest} уже существует; перезапись только "
                "с --force (закоммиченные фикстуры так не затирай)",
                file=sys.stderr,
            )
            return 2

    try:
        data = Path(args.pcap).read_bytes()
        packets = list(iter_packets(data))
    except PcapError as exc:
        print(f"ошибка: {exc}", file=sys.stderr)
        return 2
    except OSError as exc:
        print(f"ошибка доступа к файлу: {exc}", file=sys.stderr)
        return 1

    dut_address = resolve_dut_address(packets, args.device)
    if args.fixture is not None:
        try:
            doc = build_fixture(
                packets, dut_address=dut_address,
                source=str(args.pcap),
            )
        except FixtureBuildError as exc:
            print(f"ошибка сборки фикстуры: {exc}", file=sys.stderr)
            return 3
        Path(args.fixture).write_text(
            json.dumps(doc, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        print(
            f"записано {args.fixture}: {len(doc['cases'][0]['steps'])} "
            "шагов (сверь с g710_replay и QA, не коммить вслепую)",
            file=sys.stderr,
        )
        return 0
    records = extract_reports(packets, dut_address)
    if args.json:
        print(json.dumps(records, indent=2, ensure_ascii=False))
    else:
        print(reports_to_markdown(records, source=str(args.pcap)))
    return 0


if __name__ == "__main__":
    sys.exit(main())