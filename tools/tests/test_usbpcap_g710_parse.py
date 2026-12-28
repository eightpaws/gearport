#!/usr/bin/env python3
"""WP5 (72h-E-w4c) · тесты tools/usbpcap_g710_parse.py на синтетическом pcap.

Запуск: python tools/tests/test_usbpcap_g710_parse.py -v
Файлы - в tempfile, вне реальных захватов.
"""

from __future__ import annotations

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


if __name__ == "__main__":
    unittest.main(verbosity=2)