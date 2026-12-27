"""The lead criterion is independent of Chromium and crashes."""
from unittest import TestCase, main
from progress import blood_lead, functional_lead, goal_report


class GoalTest(TestCase):
    def results(self, functional, visual):
        def pair(margin):
            return dict(current=100+margin, blood=100, only_rust=20+margin, missed_blood=20)
        return dict(testharness=pair(functional), reftest=pair(visual), crashtest=pair(-1))

    def test_functional_gate_requires_a_strict_lead_and_ignores_other_groups(self):
        self.assertFalse(functional_lead(self.results(-1, 80)))
        self.assertFalse(functional_lead(self.results(0, 1)))
        self.assertTrue(functional_lead(self.results(1, -80)))
        self.assertFalse(blood_lead(self.results(1, -80)))

    def test_report_separates_functional_lead_from_combined_goal(self):
        lines = goal_report(self.results(1,-2))
        self.assertIn("**Crowser leads Blood by 1 functional file.**", lines)
        self.assertTrue(any("combined goal requires" in s for s in lines))
        self.assertIn("Functional totals are tied", " ".join(goal_report(self.results(0,3))))
        self.assertIn("needs 5 more passes", " ".join(goal_report(self.results(-4,5))))

    def test_both_suites_must_lead(self):
        for gaps in [(0,0), (10,0), (0,10), (-1,8), (6,-1)]:
            with self.subTest(gaps=gaps):
                self.assertFalse(blood_lead(self.results(*gaps)))
        self.assertTrue(blood_lead(self.results(1,1)))

    def test_tie_needs_one_more(self):
        self.assertIn("| Functional files | 20 | 20 | +0 | 1 |", goal_report(self.results(0,-1)))

    def test_mismatched_file_totals_are_rejected(self):
        counts=self.results(1,2)
        counts["testharness"]["only_rust"]+=1
        with self.assertRaises(ValueError):
            goal_report(counts)


if __name__ == "__main__":
    main()
