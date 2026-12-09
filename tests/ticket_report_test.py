#!/usr/bin/env python3
"""Check conservative ticket-completion evidence gates."""
import importlib.util
import subprocess
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location('ticket_report', Path(__file__).resolve().parents[1] / 'scripts/ticket_report.py')
report = importlib.util.module_from_spec(spec)
spec.loader.exec_module(report)


class CompletionTest(unittest.TestCase):
    def setUp(self):
        self.evidence = {'result': 'PASS', 'revision': 'abc', 'procedure': 'run check',
                         'environment': 'Linux PTY', 'record': 'docs/verification.md#example'}
        self.criterion = {'description': 'observable behavior', 'requirements': ['SYS-001'],
                          'tests': ['T-001'], 'evidence': [self.evidence]}
        self.ticket = {'criteria_reviewed': True, 'criteria': [self.criterion]}

    def test_all_criteria_need_complete_passing_evidence(self):
        current = lambda item: item.get('revision') == 'abc'
        self.assertTrue(report.complete(self.ticket, current))
        self.ticket['criteria'].append({'description': 'another', 'requirements': ['SYS-002'],
                                        'tests': ['T-002'], 'evidence': []})
        self.assertFalse(report.complete(self.ticket, current))

    def test_missing_failed_stale_and_dirty_are_open(self):
        for key, value in [('result', 'FAIL'), ('revision', 'old'), ('record', ''),
                           ('environment', ''), ('procedure', '')]:
            original = self.evidence[key]
            self.evidence[key] = value
            self.assertFalse(report.complete(self.ticket, lambda item: item.get('revision') == 'abc'), key)
            self.evidence[key] = original
        self.assertFalse(report.complete(self.ticket, lambda item: False))
        self.ticket['criteria_reviewed'] = False
        self.assertFalse(report.complete(self.ticket, lambda item: True))

    def test_malformed_attestations_remain_open(self):
        self.ticket['criteria_reviewed'] = 'false'
        self.assertFalse(report.complete(self.ticket, lambda item: True))
        self.ticket['criteria_reviewed'] = True
        for field in ('requirements', 'tests', 'evidence'):
            original = self.criterion[field]
            for invalid in ('not a list', [], [None]):
                self.criterion[field] = invalid
                self.assertFalse(report.complete(self.ticket, lambda item: True), (field, invalid))
            self.criterion[field] = original
        for field in ('description',):
            self.criterion[field] = '  '
            self.assertFalse(report.complete(self.ticket, lambda item: True))
        self.criterion['description'] = 'observable behavior'
        for field in ('procedure', 'environment', 'record'):
            original = self.evidence[field]
            self.evidence[field] = True
            self.assertFalse(report.complete(self.ticket, lambda item: True), field)
            self.evidence[field] = original

    def test_inventory_excludes_groups_and_assigns_prerequisites(self):
        text = '| SL-01 | P1 | — | scope | x | y |\n| P-10 | P0 | P-10.4 | V1 | x | y | z |\n| L-11 | P1 | V1-21 | scope | x | y |\n| L-19 | P3 | P-09.1 | V2 | scope | x | y |'
        self.assertEqual(report.inventory(text), {'SL-01': 'V1', 'L-11': 'V3', 'L-19': 'V2'})

    def test_scope_hash_tracks_last_column_acceptance(self):
        before = '| P-10.1 | P0 | P-06 | V1 | Implement wait | SYS-014 | Original acceptance |'
        after = before.replace('Original acceptance', 'Changed acceptance')
        self.assertNotEqual(report.scope_hashes(before), report.scope_hashes(after))


class FreshnessTest(unittest.TestCase):
    def test_real_repository_freshness(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def git(*args):
                return subprocess.run(['git', *args], cwd=root, check=True, capture_output=True, text=True).stdout.strip()
            git('init', '-q')
            git('config', 'user.name', 'Test')
            git('config', 'user.email', 'test@example.invalid')
            (root / 'src').mkdir()
            (root / 'src' / 'code').write_text('original')
            (root / 'evidence.md').write_text('passing result')
            (root / 'linked.md').symlink_to('evidence.md')
            git('add', 'src/code', 'evidence.md', 'linked.md')
            git('commit', '-qm', 'baseline')
            revision = git('rev-parse', 'HEAD')
            old_root = report.ROOT
            report.ROOT = root
            self.addCleanup(setattr, report, 'ROOT', old_root)
            evidence = {'revision': revision, 'affected_paths': ['src'], 'record': 'evidence.md#result'}
            self.assertTrue(report.evidence_current(evidence))
            for record in ('missing.md', '../outside', ':bad', '/absolute', ''):
                self.assertFalse(report.evidence_current({**evidence, 'record': record}), record)
            (root / 'untracked.md').write_text('uncommitted result')
            self.assertFalse(report.evidence_current({**evidence, 'record': 'untracked.md'}))
            self.assertFalse(report.evidence_current({**evidence, 'record': 'linked.md'}))
            (root / 'evidence.md').write_text('changed result')
            self.assertFalse(report.evidence_current(evidence))
            git('add', 'evidence.md')
            self.assertFalse(report.evidence_current(evidence))
            (root / 'evidence.md').write_text('passing result')
            self.assertFalse(report.evidence_current(evidence))  # The index still differs.
            git('add', 'evidence.md')
            self.assertTrue(report.evidence_current(evidence))
            for invalid in (['src', 'missing'], ['s*'], [':(exclude)src'], ['../outside'], ['-bad'], 'src'):
                self.assertFalse(report.evidence_current({**evidence, 'affected_paths': invalid}))
            self.assertFalse(report.evidence_current({**evidence, 'revision': 'HEAD'}))
            (root / 'src' / 'code').write_text('changed')
            self.assertFalse(report.evidence_current(evidence))
            git('add', 'src/code')
            self.assertFalse(report.evidence_current(evidence))
            (root / 'src' / 'code').write_text('original')
            self.assertFalse(report.evidence_current(evidence))  # Staged changes still differ.
            (root / 'src' / 'code').write_text('changed')
            git('commit', '-qm', 'change')
            self.assertFalse(report.evidence_current(evidence))
            evidence['revision'] = git('rev-parse', 'HEAD')
            self.assertTrue(report.evidence_current(evidence))
            (root / 'src' / 'new').write_text('new')
            self.assertFalse(report.evidence_current(evidence))


if __name__ == '__main__':
    unittest.main()
