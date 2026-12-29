import unittest

from sample import parse_footprint, parse_ps


class SampleTests(unittest.TestCase):
    def test_ps(self):
        self.assertEqual(parse_ps("  114.5  9876\n"), ("114.5", 9876))
        self.assertEqual(parse_ps("0  10"), ("0", 10))

    def test_invalid_ps(self):
        for text in ("", "1.2 34 process", "1 2\n3 4", "1,2 34"):
            with self.assertRaises(ValueError):
                parse_ps(text)

    def test_footprint(self):
        self.assertEqual(parse_footprint(
            "    phys_footprint: 6384 KB\n    phys_footprint_peak: 8192 KB\n"
        ), 6384 * 1024)
        text = "Process: ignored\n  Physical footprint: 1.5 MiB\nFootprint (peak): 3 MB"
        self.assertEqual(parse_footprint(text), 1572864)
        self.assertEqual(parse_footprint("Footprint: 64K\n"), 65536)
        self.assertEqual(parse_footprint("Footprint: 91 bytes"), 91)

    def test_unavailable_or_ambiguous(self):
        for text in ("", "permission denied", "Footprint (peak): 32 MB",
                     "Footprint: 1 MB\nFootprint: 2 MB", "Footprint: 4 MB extra"):
            self.assertIsNone(parse_footprint(text))
