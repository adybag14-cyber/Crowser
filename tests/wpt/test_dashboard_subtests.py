"""Small correctness checks for the named results archive."""
import unittest

from dashboard_compare import named
from dashboard_subtests import PRODUCTS, join_names, verify_names


def results(*groups):
    return {engine: ("OK", named(checks), False) for engine,checks in zip(PRODUCTS,groups)}


class IdentityTests(unittest.TestCase):
    def test_exact_match_preserves_duplicate_order_and_unreported_names(self):
        rows = results([("a","FAIL"), ("a","PASS"), ("b","NOTRUN"), ("shared","PASS")],
                       [("a","PASS"), ("extra","SKIP"), ("shared","PASS")],
                       [("a","PASS"), ("a","PASS"), ("missing","FAIL")])
        items = list(join_names(rows))
        self.assertEqual(items, [
            ["a",1,"FAIL","PASS","PASS"],
            ["a",2,"PASS",None,"PASS"],
            ["missing",1,None,None,"FAIL"],
            ["b",1,"NOTRUN",None,None],
            ["shared",1,"PASS","PASS",None],
            ["extra",1,None,"SKIP",None]])
        verify_names(items,rows)
        for changed in (items[1:], items[:-1], items+items[:1],
                        items+[["fake",1,None,None,None]]):
            with self.assertRaises(ValueError):
                verify_names(changed,rows)

    def test_subtests_keep_exact_strings(self):
        checks = [("", "PASS"), ("A\nB", "TIMEOUT"), ("A B", "PASS"),
                  ("é","FAIL"), ("e\u0301","PASS"), ("A\nB","NOTRUN")]
        rows = results(checks, [], checks)
        merged = list(join_names(rows))
        self.assertEqual([(n, i) for n, i, *_ in merged],
                         [("",1), ("A\nB",1), ("A B",1), ("é",1), ("e\u0301",1), ("A\nB",2)])
        verify_names(merged,rows)
        merged[1][2] = "PASS"
        with self.assertRaises(ValueError):
            verify_names(merged,rows)

    def test_visual_page_without_names_does_not_create_an_assertion(self):
        rows = results([],[],[])
        self.assertEqual(list(join_names(rows)),[])
        verify_names([],rows)


if __name__ == "__main__":
    unittest.main()
