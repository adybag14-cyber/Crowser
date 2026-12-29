"""Self-contained checks of URL scoring and subtest matching."""
import io
import json
import unittest

from dashboard_collect import complete, direct, protocol
from dashboard_compare import named, tally
from dashboard_names import read_results


class Results(unittest.TestCase):
    def test_no_credit_for_empty_or_failed_harness(self):
        self.assertFalse(complete("OK", [], "testharness"))
        self.assertFalse(complete("ERROR", [["same","PASS"]], "test262"))
        self.assertFalse(complete("OK", [["a","PASS"],["b","NOTRUN"]], "wdspec"))
        self.assertTrue(complete("PASS", [], "crashtest"))
        self.assertFalse(complete("SKIP", [], "aamtest"))

    def test_named_denominator_tracks_repetitions_and_independent_order(self):
        chrome = named([("a","PASS"),("b","PASS"),("a","FAIL")])
        blood = named([("b","PASS"),("a","PASS"),("a","PASS")])
        candidate = named([("a","FAIL"),("extra","PASS"),("a","PASS")])
        score = tally("testharness", {"chrome":("OK",chrome,False),
            "blood":("OK",blood,False), "crowser":("OK",candidate,False)})
        self.assertEqual(score["blood"], 1)
        self.assertEqual(score["chrome"], 0)
        self.assertEqual(score["crowser"], 0)
        self.assertEqual(score["crowser_subpasses"], 2)
        self.assertEqual(score["crowser_passes_on_set"], 1)
        self.assertEqual(score["crowser_missed_passes"], 2)
        self.assertEqual(score["crowser_missing"], 1)
        self.assertEqual(score["crowser_extra"], 1)
        self.assertEqual(score["common"], 2)
        self.assertEqual(score["either_only"], 1)
        self.assertEqual(score["blood_only"], 1)

    def test_disagreeing_aggregates_are_rejected(self):
        row = dict(id="a",status=0,subtests=[["x",1]],total=1,passed=1)
        row["pass"] = True
        with self.assertRaises(ValueError):
            direct(row,"testharness")
        row["passed"] = 0
        with self.assertRaises(ValueError):
            direct(row,"testharness")
        row["pass"] = False
        self.assertEqual(direct(row,"testharness"),["a","OK",[["x","FAIL"]],False])
        row["subtests"][0][1] = -1
        with self.assertRaises(ValueError):
            direct(row,"testharness")

    def test_unavailable_and_failed_requests_are_visible(self):
        self.assertEqual(direct({"pass":False,"id":"x","notrun":"H3"},"testharness")[1],"NOTRUN")
        self.assertEqual(direct({"pass":False,"id":"x","error":"timeout"},"crashtest")[1],"TIMEOUT")
        self.assertEqual(direct({"pass":False,"id":"x","error":"HTTP 404"},"test262")[1],"ERROR")

    def test_report_stream_uses_structural_json_boundaries(self):
        entries = [dict(test="/a?test=1",status="OK",subtests=[
            dict(name="quoted \"]},"+"λ"*550000,status="PASS")]),
            dict(test="/b",status="SKIP",subtests=[])]
        text = json.dumps(dict(results=entries,run_info={"product":"chrome"}),ensure_ascii=False)
        actual = list(read_results(io.StringIO(text)))
        self.assertEqual(entries,actual)
        self.assertEqual(protocol(actual[0])[0],"a?test=1")
        with self.assertRaises(ValueError):
            list(read_results(io.StringIO(text[:300000])))


if __name__=="__main__":
    unittest.main()
