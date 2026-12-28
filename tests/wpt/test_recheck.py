import csv
import gzip
import io
import unittest

from recheck import count_cases, encode


class RecheckTest(unittest.TestCase):
    first = ["testharness", "a", "pass", "fail", "pass", "pass", 1, 1, 60, "fail", 0, 1, 3]
    second = ["testharness", "b", "fail", "pass", "fail", "timeout", "", "", 150, "pass", 2, 2, 50]

    def paired(self, rows):
        trial, archive = {}, {}
        for kind, test, candidate, blood, chrome, *_ in [self.first, self.second]:
            trial[kind, test] = {"crowser": candidate, "chromium": chrome}
            archive[kind, test] = {"blood": blood}
        text = gzip.decompress(encode(rows)).decode("utf8")
        return count_cases(csv.DictReader(io.StringIO(text)), trial, archive)["testharness"]

    def test_tie_keeps_strict_gaps_and_control_variation(self):
        counts = self.paired([self.first, self.second])
        for key in ("crowser", "blood", "chromium", "blood_timeouts", "blood_gained", "blood_lost",
                    "chromium_gained", "chromium_lost", "chromium_missed", "chromium_extra"):
            self.assertEqual(counts[key], 1, key)

    def test_missing_and_duplicate_ids(self):
        for rows in [[self.first], [self.first, self.second, self.second]]:
            with self.assertRaises(ValueError):
                self.paired(rows)

    def test_archive_changes_and_bad_passes(self):
        for index, wrong in [(2, "fail"), (4, "timeout"), (6, 0), (8, -4), (9, "not-tested")]:
            row = self.first.copy()
            row[index] = wrong
            with self.assertRaises(ValueError):
                self.paired([row, self.second])


if __name__ == "__main__":
    unittest.main()
