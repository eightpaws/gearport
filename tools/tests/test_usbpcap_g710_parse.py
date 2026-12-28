#!/usr/bin/env python3
"""WP5 (72h-E-w4c, волна 15/W3) · тесты tools/usbpcap_g710_parse.py
на синтетическом pcap, включая режим сборки фикстуры (--fixture).

Запуск: python tools/tests/test_usbpcap_g710_parse.py -v
Файлы - в tempfile, вне реальных захватов и вне фикстур репозитория.
"""

from __future__ import annotations

import json
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(TOOLS))

import usbpcap_g710_parse as up  # noqa: E402


# --- сборка синтетического USBPcap-пакета ------------------------------------


def usbpcap_packet(
    device: int,
    endpoint: int,
    transfer: int,
    payload: bytes,
    function: int = 0x000B,  # URB_FUNCTION_BULK_OR_INTERRUPT_TRANSFER
    status: int = 0,
) -> bytes:
    """27-байтовый USBPcap-заголовок + payload."""
    header = struct.pack(
        up.HEADER_STRUCT.format,
        up.USBPCAP_HEADER_LEN,
        0x1234,  # IRP
        status,
        function,
        0,  # info
        1,  # bus
        device,
        endpoint,
        transfer,
        len(payload),
    )
    return header + payload


def record_header(ts_sec: int, ts_usec: int, length: int) -> bytes:
    return struct.pack(up.RECORD_STRUCT.format, ts_sec, ts_usec, length, length)


def build_pcap(packets: list[bytes], *, nano: bool = False,
               network: int = up.DLT_USBPCAP, endian: str = "<") -> bytes:
    """Глобальный заголовок + записи (кожух libpcap).

    `endian=">"` строит BE-файл: магическое число - в BE-представлении,
    поле заголовка (версия, snaplen, network) и record-заголовки - тоже BE.
    """
    fmt = {"<": "<I", ">": ">I"}[endian]
    magic = up.PCAP_NANOSEC_MAGIC if nano else up.LIBPCAP_MAGIC
    out = struct.pack(fmt, magic)
    out += struct.pack(f"{endian}HHiIII", 2, 0, 0, 0, 1500, network)
    rec_fmt = f"{endian}IIII"
    ts = 1000
    for i, body in enumerate(packets):
        out += struct.pack(rec_fmt, ts + i, 0, len(body), len(body))
        out += body
    return out


def descriptor_packet(device: int, vid: int = up.G710_VID,
                       pid: int = up.G710_PID) -> bytes:
    """IN-пакет с дескриптором устройства (сценарий A)."""
    # bLength=0x12, bDescriptorType=1, bcdUSB=0x0200, класс/подкласс/
    # протокол/maxpacket0, bcdDevice, VID/ID...
    desc = bytearray(18)
    desc[0] = 0x12
    desc[1] = 0x01
    desc[2] = 0x00
    desc[3] = 0x02
    struct.pack_into("<H", desc, 8, vid)
    struct.pack_into("<H", desc, 10, pid)
    return usbpcap_packet(device, 0x80, 2, bytes(desc), function=0x0013)


# --- тесты -------------------------------------------------------------------


class TestGlobalHeader(unittest.TestCase):
    def test_le_microseconds(self):
        data = build_pcap([])
        meta = up.parse_global_header(data)
        self.assertEqual(meta["network"], up.DLT_USBPCAP)
        self.assertFalse(meta["nano"])
        self.assertEqual(meta["snaplen"], 1500)

    def test_be_detected(self):
        data = build_pcap([], endian=">")
        meta = up.parse_global_header(data)
        self.assertEqual(meta["endian"], ">")
        # поля BE-файла читаются как BE
        self.assertEqual(meta["version"], (2, 0))
        self.assertEqual(meta["snaplen"], 1500)
        self.assertEqual(meta["network"], up.DLT_USBPCAP)

    def test_be_nano_detected(self):
        data = build_pcap([], nano=True, endian=">")
        meta = up.parse_global_header(data)
        self.assertEqual(meta["endian"], ">")
        self.assertTrue(meta["nano"])

    def test_short_file_raises(self):
        with self.assertRaises(up.PcapTruncatedError):
            up.parse_global_header(b"\xd4\xc3\xb2\xa1" + bytes(10))

    def test_nano_magic(self):
        data = build_pcap([], nano=True)
        meta = up.parse_global_header(data)
        self.assertTrue(meta["nano"])

    def test_bad_magic_raises(self):
        with self.assertRaises(up.PcapHeaderError):
            up.parse_global_header(b"NOPE" + bytes(20))

    def test_wrong_network_raises(self):
        data = build_pcap([], network=1)
        with self.assertRaises(up.PcapHeaderError):
            up.parse_global_header(data)
        with self.assertRaises(up.PcapHeaderError):
            list(up.iter_packets(data))


class TestUsbpcapHeader(unittest.TestCase):
    def test_roundtrip(self):
        pkt = usbpcap_packet(7, 0x81, 1, b"\x03\x01\x00\x00\x00")
        p = up.parse_usbpcap_header(pkt)
        self.assertEqual(p["device"], 7)
        self.assertEqual(p["endpoint"], 0x81)
        self.assertEqual(p["direction"], "IN")
        self.assertEqual(p["transfer"], 1)
        self.assertEqual(p["payload"], b"\x03\x01\x00\x00\x00")

    def test_out_direction(self):
        pkt = usbpcap_packet(7, 0x01, 2, b"\x00" * 8)
        p = up.parse_usbpcap_header(pkt)
        self.assertEqual(p["direction"], "OUT")

    def test_short_header_raises(self):
        with self.assertRaises(up.PcapTruncatedError):
            up.parse_usbpcap_header(b"\x00" * 10)


class TestIterPackets(unittest.TestCase):
    def test_two_packets(self):
        bodies = [
            usbpcap_packet(3, 0x81, 1, b"\x03\x01\x00\x00\x00"),
            usbpcap_packet(3, 0x81, 1, b"\x03\x02\x00\x00"),
        ]
        data = build_pcap(bodies)
        packets = list(up.iter_packets(data))
        self.assertEqual(len(packets), 2)
        self.assertEqual(packets[0][1]["device"], 3)
        # ts в секундах
        self.assertAlmostEqual(packets[0][0], 1000.0, places=6)

    def test_truncated_tail_stops(self):
        bodies = [usbpcap_packet(3, 0x81, 1, b"\x03\x01\x00\x00\x00")]
        data = build_pcap(bodies) + b"\x01\x02"
        packets = list(up.iter_packets(data))
        self.assertEqual(len(packets), 1)

    def test_be_capture_roundtrip(self):
        bodies = [
            descriptor_packet(9),
            usbpcap_packet(9, 0x81, 1, b"\x03\x01\x00\x00\x00"),
        ]
        data = build_pcap(bodies, endian=">")
        packets = list(up.iter_packets(data))
        self.assertEqual(len(packets), 2)
        self.assertEqual(packets[0][1]["device"], 9)
        self.assertAlmostEqual(packets[0][0], 1000.0, places=6)
        records = up.extract_reports(packets)
        self.assertTrue(any(r["report"] == "дескриптор" for r in records))
        self.assertTrue(any(r["report"] == "репорт 3" for r in records))

    def test_nano_scale(self):
        body = usbpcap_packet(3, 0x81, 1, b"\x03\x01\x00\x00\x00")
        head = struct.pack("<I", up.LIBPCAP_MAGIC) + struct.pack(
            up.GLOBAL_STRUCT.format, 2, 0, 0, 0, 1500, up.DLT_USBPCAP
        )
        rec = struct.pack("<IIII", 1000, 500000, len(body), len(body)) + body
        # мкс-магия: 1000 с + 500000 мкс = 1000.5
        us = list(up.iter_packets(head + rec))
        self.assertAlmostEqual(us[0][0], 1000.5, places=6)
        # нс-магия: те же числа = 1000 с + 500000 нс
        head_ns = struct.pack("<I", up.PCAP_NANOSEC_MAGIC) + head[4:]
        ns = list(up.iter_packets(head_ns + rec))
        self.assertAlmostEqual(ns[0][0], 1000.0005, places=6)


class TestReport3Decode(unittest.TestCase):
    def test_g_keys(self):
        for n in range(1, 7):
            text = up.report3_decode(bytes([n, 0, 0, 0]))
            self.assertEqual(text, f"G{n} (KEY_MACRO{n})")

    def test_m_keys(self):
        for n in range(1, 4):
            text = up.report3_decode(bytes([0x10 + n, 0, 0, 0]))
            self.assertEqual(text, f"M{n} (KEY_MACRO_PRESET{n})")

    def test_record_start(self):
        self.assertEqual(
            up.report3_decode(b"\x21\x00\x00\x00"),
            "M-R (KEY_MACRO_RECORD_START)",
        )

    def test_unknown_code(self):
        self.assertIn("неизвестный код", up.report3_decode(b"\x55\x00\x00\x00"))

    def test_bad_length(self):
        self.assertIn("неверная длина", up.report3_decode(b"\x01\x00\x00"))


class TestFeatureDecodes(unittest.TestCase):
    def test_frame_0305_on(self):
        text = up.decode_frame_0305(b"\x05\x01\x19\x49\x51\xff\xff")
        self.assertIn("ВКЛ", text)

    def test_frame_0305_off(self):
        text = up.decode_frame_0305(b"\x05\x00\x19\x49\x51\xff\xff")
        self.assertIn("ВЫКЛ", text)

    def test_frame_0305_bad_length(self):
        self.assertIn("неверная длина", up.decode_frame_0305(b"\x05\x01"))

    def test_feature6_shift(self):
        text = up.decode_feature6(b"\x40")
        self.assertIn("0x40", text)
        self.assertIn("0x4", text)

    def test_feature9_mirror_off(self):
        text = up.decode_feature9(b"\x00" * 13)
        self.assertIn("ОТКЛ", text)

    def test_feature9_pairs(self):
        text = up.decode_feature9(b"\x3a\x00\x3b\x00")
        self.assertIn("3a00", text)
        self.assertIn("2 клавиш", text)

    def test_feature8_get_default_note(self):
        self.assertIn("дефолт", up.decode_feature8(b"\x02"))


class TestResolveDutAddress(unittest.TestCase):
    def test_descriptor_scan_finds_address(self):
        data = build_pcap([descriptor_packet(9)])
        packets = list(up.iter_packets(data))
        self.assertEqual(up.find_device_address(packets), 9)

    def test_other_device_not_matched(self):
        data = build_pcap([descriptor_packet(9, vid=0x046d, pid=0xC52B)])
        packets = list(up.iter_packets(data))
        self.assertIsNone(up.find_device_address(packets))

    def test_explicit_address_wins(self):
        self.assertEqual(up.resolve_dut_address([], 5), 5)


class TestExtractReports(unittest.TestCase):
    def make_packets(self):
        bodies = [
            descriptor_packet(9, 0x046D, 0xC24D),
            # INT: репорт 3, G1
            usbpcap_packet(9, 0x81, 1, b"\x03\x01\x00\x00\x00"),
            # INT: репорт 3, M2
            usbpcap_packet(9, 0x81, 1, b"\x03\x12\x00\x00\x00"),
            # INT: 0x0305 game mode on
            usbpcap_packet(9, 0x81, 1,
                           b"\x05\x01\x19\x49\x51\xff\xff"),
            # чужое устройство - не должно попасть
            usbpcap_packet(4, 0x81, 1, b"\x03\x01\x00\x00\x00"),
            # INT: репорт 1 NKRO
            usbpcap_packet(9, 0x81, 1, b"\x01" + b"\x00" * 8),
        ]
        return list(up.iter_packets(build_pcap(bodies)))

    def test_filter_by_descriptor(self):
        packets = self.make_packets()
        records = up.extract_reports(packets)
        # 4 отчёта DUT + 1 справочный кадр дескриптора
        self.assertEqual(len(records), 5)
        kinds = [r["report"] for r in records]
        self.assertIn("репорт 3", kinds)
        self.assertIn("0x0305", kinds)
        self.assertIn("дескриптор", kinds)
        for r in records:
            self.assertEqual(r["device"], 9)
        texts = [r["decoded"] for r in records]
        self.assertIn("G1 (KEY_MACRO1)", texts)
        self.assertIn("M2 (KEY_MACRO_PRESET2)", texts)
        self.assertTrue(any("ВКЛ" in t for t in texts))

    def test_missing_descriptor_warns_and_keeps_all(self):
        bodies = [usbpcap_packet(4, 0x81, 1, b"\x03\x01\x00\x00\x00")]
        packets = list(up.iter_packets(build_pcap(bodies)))
        # чужой дескриптор не матчится
        recs = up.extract_reports(packets, dut_address=None)
        self.assertEqual(len(recs), 1)
        self.assertEqual(recs[0]["device"], 4)

    def test_explicit_address(self):
        packets = self.make_packets()
        records = up.extract_reports(packets, dut_address=4)
        self.assertEqual(len(records), 1)
        self.assertEqual(records[0]["device"], 4)


class TestMarkdown(unittest.TestCase):
    def test_table_shape(self):
        bodies = [descriptor_packet(9),
                  usbpcap_packet(9, 0x81, 1, b"\x03\x01\x00\x00\x00")]
        packets = list(up.iter_packets(build_pcap(bodies)))
        records = up.extract_reports(packets)
        md = up.reports_to_markdown(records, source="synthetic.pcap")
        self.assertIn("| # | ts (сек) |", md)
        self.assertIn("репорт 3", md)
        self.assertIn("G1 (KEY_MACRO1)", md)
        self.assertIn("Всего записей: 2.", md)


class TestCliEndToEnd(unittest.TestCase):
    """CLI проверка: путь-аргумент, markdown на stdout, код 0."""

    def test_cli_runs(self):
        bodies = [descriptor_packet(9),
                  usbpcap_packet(9, 0x81, 1, b"\x03\x01\x00\x00\x00")]
        with tempfile.NamedTemporaryFile(suffix=".pcap", delete=False) as f:
            f.write(build_pcap(bodies))
            name = f.name
        try:
            r = subprocess.run(
                [sys.executable, str(TOOLS / "usbpcap_g710_parse.py"), name],
                capture_output=True, text=True,
            )
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertIn("G1 (KEY_MACRO1)", r.stdout)
            self.assertIn("Всего записей: 2.", r.stdout)
        finally:
            Path(name).unlink()


# --- режим сборки фикстуры (волна 15/W3) --------------------------------------


def _feature_packet(device: int, wvalue: int, data: bytes) -> bytes:
    """CTRL-пакет с данными фичи (wValue + данные)."""
    return usbpcap_packet(device, 0x02, 2, struct.pack("<H", wvalue) + data)


def full_capture_bodies() -> list[bytes]:
    """Полный синтетический захват: дескриптор + все типы отчётов."""
    return [
        descriptor_packet(9),
        # INT: репорт 3, G1 (id + тело)
        usbpcap_packet(9, 0x81, 1, b"\x03\x01\x00\x00\x00"),
        # INT: репорт 3, M2
        usbpcap_packet(9, 0x81, 1, b"\x03\x12\x00\x00\x00"),
        # INT: репорт 5, игровой режим ВКЛ (полный кадр с id)
        usbpcap_packet(9, 0x81, 1, b"\x05\x01\x19\x49\x51\xff\xff"),
        # INT: NKRO - справочный, в фикстуру не берётся
        usbpcap_packet(9, 0x81, 1, b"\x01" + b"\x00" * 8),
        # чужое устройство - не должно попасть
        usbpcap_packet(4, 0x81, 1, b"\x03\x01\x00\x00\x00"),
        # CTRL: фича 6 (LED), фича 8 (подсветка),
        # фича 9 (маппинг и зеркало Off)
        _feature_packet(9, 0x0306, b"\x30"),
        _feature_packet(9, 0x0308, b"\x02"),
        _feature_packet(9, 0x0309, bytes.fromhex("3a003b003c003d003e003f00")),
        _feature_packet(9, 0x0309, b"\x00" * 13),
    ]


class TestExpectForReport(unittest.TestCase):
    def test_report3_kinds(self):
        self.assertEqual(up.expect_for_report(3, b"\x01\x00\x00\x00"),
                         {"kind": "g-key", "index": 1})
        self.assertEqual(up.expect_for_report(3, b"\x06\x00\x00\x00"),
                         {"kind": "g-key", "index": 6})
        self.assertEqual(up.expect_for_report(3, b"\x11\x00\x00\x00"),
                         {"kind": "m-key", "index": 1})
        self.assertEqual(up.expect_for_report(3, b"\x13\x00\x00\x00"),
                         {"kind": "m-key", "index": 3})
        self.assertEqual(up.expect_for_report(3, b"\x21\x00\x00\x00"),
                         {"kind": "record-start"})

    def test_report3_unknown_code_raises(self):
        with self.assertRaises(up.FixtureBuildError):
            up.expect_for_report(3, b"\x07\x00\x00\x00")

    def test_report3_bad_length_raises(self):
        with self.assertRaises(up.FixtureBuildError):
            up.expect_for_report(3, b"\x01\x00\x00")

    def test_game_mode(self):
        self.assertEqual(
            up.expect_for_report(5, b"\x05\x01\x19\x49\x51\xff\xff"),
            {"kind": "game-mode", "on": True})
        self.assertEqual(
            up.expect_for_report(5, b"\x05\x00\x19\x49\x51\xff\xff"),
            {"kind": "game-mode", "on": False})

    def test_leds_and_backlight(self):
        self.assertEqual(up.expect_for_report(6, b"\x30"),
                         {"kind": "leds", "bits": 3})
        self.assertEqual(up.expect_for_report(8, b"\x02"),
                         {"kind": "backlight", "brightness": 2})

    def test_feature9_variants(self):
        self.assertEqual(
            up.expect_for_report(
                9, bytes.fromhex("3a003b003c003d003e003f00")),
            {"kind": "gkey-mapping",
             "usages": [0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F]})
        self.assertEqual(up.expect_for_report(9, b"\x00" * 13),
                         {"kind": "mirror-disabled"})

    def test_report9_zero12_is_mapping_not_mirror(self):
        # 12 нулей - валидный маппинг, НЕ зеркало Off (как в Rust QA)
        got = up.expect_for_report(9, b"\x00" * 12)
        self.assertEqual(got["kind"], "gkey-mapping")
        self.assertEqual(got["usages"], [0, 0, 0, 0, 0, 0])

    def test_unsupported_id_raises(self):
        with self.assertRaises(up.FixtureBuildError):
            up.expect_for_report(7, b"\x00")


class TestFixtureBuild(unittest.TestCase):
    def test_full_capture_steps(self):
        packets = list(up.iter_packets(build_pcap(full_capture_bodies())))
        doc = up.build_fixture(packets, source="synthetic.pcap")
        self.assertEqual(doc["schema_version"], 1)
        self.assertEqual(doc["specimen"], "g710-001")
        self.assertEqual(len(doc["cases"]), 1)
        steps = doc["cases"][0]["steps"]
        # 2 x репорт 3 + репорт 5 + NKRO пропущен + фичи 6/8/9/9
        self.assertEqual(len(steps), 7)
        kinds = [s["expect"]["kind"] for s in steps]
        self.assertEqual(
            kinds,
            ["g-key", "m-key", "game-mode", "leds", "backlight",
             "gkey-mapping", "mirror-disabled"])
        by_kind = {s["expect"]["kind"]: s for s in steps}
        # репорт 3: тело без id; репорт 5: полный кадр с 0x05
        self.assertEqual(by_kind["g-key"]["payload"], "01000000")
        self.assertEqual(by_kind["game-mode"]["payload"],
                         "0501194951ffff")
        # только DUT-пакеты, чужие отфильтрованы
        self.assertTrue(all(s["expect"]["kind"] for s in steps))

    def test_explicit_dut_address(self):
        packets = list(up.iter_packets(
            build_pcap(full_capture_bodies()),))
        doc = up.build_fixture(packets, dut_address=9)
        self.assertEqual(len(doc["cases"][0]["steps"]), 7)

    def test_no_descriptor_raises(self):
        bodies = [usbpcap_packet(4, 0x81, 1, b"\x01" + b"\x00" * 8)]
        packets = list(up.iter_packets(build_pcap(bodies)))
        with self.assertRaises(up.FixtureBuildError):
            up.build_fixture(packets)

    def test_empty_dut_raises(self):
        bodies = [descriptor_packet(9)]
        packets = list(up.iter_packets(build_pcap(bodies)))
        with self.assertRaises(up.FixtureBuildError):
            up.build_fixture(packets)

    def test_unknown_int_report_raises(self):
        bodies = [descriptor_packet(9),
                  usbpcap_packet(9, 0x81, 1, b"\x42" + b"\x00")]
        packets = list(up.iter_packets(build_pcap(bodies)))
        with self.assertRaises(up.FixtureBuildError):
            up.build_fixture(packets)

    def test_bad_game_mode_raises(self):
        bodies = [descriptor_packet(9),
                  usbpcap_packet(9, 0x81, 1, b"\x05\x01\x19\x48\x51\xff\xff")]
        packets = list(up.iter_packets(build_pcap(bodies)))
        with self.assertRaises(up.FixtureBuildError):
            up.build_fixture(packets)


class TestFixtureInterop(unittest.TestCase):
    """Сгенерированный документ должен читаться tools/differential_runner."""

    def test_differential_runner_loads(self):
        sys.path.insert(0, str(TOOLS))
        import differential_runner as dr
        packets = list(up.iter_packets(build_pcap(full_capture_bodies())))
        doc = up.build_fixture(packets, source="interop")
        tmp = Path(tempfile.mkdtemp(prefix="w3-"))
        try:
            path = tmp / "records.json"
            path.write_text(json.dumps(doc), encoding="utf-8")
            loaded = dr.load_raw_records(path)
            self.assertEqual(loaded["specimen"], "g710-001")
            steps = [s for c in loaded["cases"] for s in c["steps"]]
            self.assertEqual(len(steps), 7)
        finally:
            import shutil
            shutil.rmtree(tmp, ignore_errors=True)


class TestFixtureCli(unittest.TestCase):
    """CLI: --fixture пишет файл; --force разрешает перезапись."""

    def _write_pcap(self) -> str:
        f = tempfile.NamedTemporaryFile(suffix=".pcap", delete=False)
        f.write(build_pcap(full_capture_bodies()))
        f.close()
        return f.name

    def test_cli_fixture_writes_file(self):
        pcap = self._write_pcap()
        out = Path(pcap + ".records.json")
        try:
            r = subprocess.run(
                [sys.executable, str(TOOLS / "usbpcap_g710_parse.py"),
                 pcap, "--fixture", str(out)],
                capture_output=True, text=True,
            )
            self.assertEqual(r.returncode, 0, r.stderr)
            doc = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(doc["specimen"], "g710-001")
            self.assertEqual(len(doc["cases"][0]["steps"]), 7)
        finally:
            Path(pcap).unlink(missing_ok=True)
            out.unlink(missing_ok=True)

    def test_cli_refuses_existing_without_force(self):
        pcap = self._write_pcap()
        out = Path(pcap + ".records.json")
        out.write_text("placeholder", encoding="utf-8")
        try:
            r = subprocess.run(
                [sys.executable, str(TOOLS / "usbpcap_g710_parse.py"),
                 pcap, "--fixture", str(out)],
                capture_output=True, text=True,
            )
            self.assertEqual(r.returncode, 2)
            self.assertEqual(out.read_text(encoding="utf-8"),
                             "placeholder")
            r2 = subprocess.run(
                [sys.executable, str(TOOLS / "usbpcap_g710_parse.py"),
                 pcap, "--fixture", str(out), "--force"],
                capture_output=True, text=True,
            )
            self.assertEqual(r2.returncode, 0, r2.stderr)
            doc = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(doc["specimen"], "g710-001")
        finally:
            Path(pcap).unlink(missing_ok=True)
            out.unlink(missing_ok=True)

    def test_cli_fixture_error_exit_3(self):
        f = tempfile.NamedTemporaryFile(suffix=".pcap", delete=False)
        f.write(build_pcap([usbpcap_packet(4, 0x81, 1, b"\x01" + b"\x00" * 8)]))
        f.close()
        out = Path(f.name + ".records.json")
        try:
            r = subprocess.run(
                [sys.executable, str(TOOLS / "usbpcap_g710_parse.py"),
                 f.name, "--fixture", str(out)],
                capture_output=True, text=True,
            )
            self.assertEqual(r.returncode, 3)
            self.assertIn("фикстур", r.stderr)
        finally:
            Path(f.name).unlink(missing_ok=True)
            out.unlink(missing_ok=True)


if __name__ == "__main__":
    unittest.main(verbosity=2)