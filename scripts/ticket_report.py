#!/usr/bin/env python3
"""Report conservative binary ticket status from the reviewed evidence register."""
import argparse
import collections
import datetime
import hashlib
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REGISTER = ROOT / 'docs/ticket-evidence.json'
TICKETS = ROOT / 'docs/tickets.md'
GROUPS = {'P-09', 'P-10', 'P-11', 'P-12', 'P-13', 'P-14', 'P-15',
          'L-01', 'L-05', 'L-09', 'L-10', 'L-20', 'L-21'}
# V1-32 explicitly remains a proposed, unapproved baseline in the backlog.
EXCLUDED_PROPOSED = {'V1-32'}


def inventory(text):
    section = ''
    items = {}
    for line in text.splitlines():
        if line.startswith('## '):
            section = line[3:]
        cells = [cell.strip() for cell in line.strip().strip('|').split('|')]
        if not cells or not re.fullmatch(r'(?:SL|ZM|V1|P|L)-\d+(?:\.\d+)?', cells[0]):
            continue
        ident = cells[0]
        if ident in GROUPS or ident in EXCLUDED_PROPOSED:
            continue
        if ident in items:
            raise ValueError(f'duplicate ticket {ident}')
        if len(cells) > 3 and cells[3] in ('V1', 'V2', 'V3'):
            release = cells[3]
        elif ident.startswith(('SL-', 'ZM-', 'V1-', 'P-')):
            release = 'V1'
        elif ident in {'L-09', 'L-10', 'L-11', 'L-12', 'L-13', 'L-14', 'L-15', 'L-18'}:
            release = 'V3'
        else:
            release = 'V2'
        items[ident] = release
    return items


def scope_hashes(text):
    result = {}
    for line in text.splitlines():
        cells = [cell.strip() for cell in line.strip().strip('|').split('|')]
        if cells and re.fullmatch(r'(?:SL|ZM|V1|P|L)-\d+(?:\.\d+)?', cells[0]):
            # Some tables put acceptance and trace in the last column rather
            # than status. Include the entire row so neither can go stale.
            result[cells[0]] = hashlib.sha256(' | '.join(cells).encode()).hexdigest()
    return result


def evidence_current(item):
    paths = item.get('affected_paths')
    revision = item.get('revision')
    record = item.get('record')
    if not isinstance(paths, list) or not paths or not isinstance(revision, str) or not re.fullmatch(r'(?:[0-9a-f]{40}|[0-9a-f]{64})', revision):
        return False
    if not isinstance(record, str) or not record.strip():
        return False
    # External records remain subject to the human evidence review. A local
    # record must exist in Git and be unchanged in the current worktree so a
    # missing or uncommitted file cannot certify a ticket.
    if not record.startswith(('https://', 'http://')):
        record_path = record.split('#', 1)[0]
        if not record_path or record_path.startswith(('-', ':', '/')) or '..' in Path(record_path).parts:
            return False
        literal_record = f':(literal){record_path}'
        tracked_record = subprocess.run(['git', 'ls-files', '--error-unmatch', '--', literal_record], cwd=ROOT, capture_output=True)
        unchanged_record = subprocess.run(['git', 'diff', '--quiet', 'HEAD', '--', literal_record], cwd=ROOT, capture_output=True)
        unchanged_index = subprocess.run(['git', 'diff', '--cached', '--quiet', 'HEAD', '--', literal_record], cwd=ROOT, capture_output=True)
        record_file = ROOT / record_path
        if (tracked_record.returncode != 0 or unchanged_record.returncode != 0 or unchanged_index.returncode != 0
                or not record_file.is_file() or record_file.resolve() != record_file):
            return False
    if any(not isinstance(p, str) or not p or p.startswith(('-', ':', '/')) or '..' in Path(p).parts for p in paths):
        return False
    valid = subprocess.run(['git', 'merge-base', '--is-ancestor', revision, 'HEAD'], cwd=ROOT, capture_output=True)
    if valid.returncode != 0:
        return False
    # A misspelled or newly introduced path must not certify unchanged evidence.
    literal_paths = [f':(literal){path}' for path in paths]
    for path in literal_paths:
        tracked = subprocess.run(['git', 'ls-tree', '-r', '--name-only', revision, '--', path], cwd=ROOT, capture_output=True)
        if tracked.returncode != 0 or not tracked.stdout:
            return False
    changed = subprocess.run(['git', 'diff', '--quiet', revision, '--', *literal_paths], cwd=ROOT, capture_output=True)
    staged = subprocess.run(['git', 'diff', '--cached', '--quiet', revision, '--', *literal_paths], cwd=ROOT, capture_output=True)
    untracked = subprocess.run(['git', 'ls-files', '--others', '--exclude-standard', '--', *literal_paths], cwd=ROOT, capture_output=True)
    return changed.returncode == 0 and staged.returncode == 0 and untracked.returncode == 0 and not untracked.stdout


def complete(ticket, is_current=evidence_current):
    criteria = ticket.get('criteria', [])
    if ticket.get('criteria_reviewed') is not True or not isinstance(criteria, list) or not criteria:
        return False
    for criterion in criteria:
        if not isinstance(criterion, dict):
            return False
        if not isinstance(criterion.get('description'), str) or not criterion['description'].strip():
            return False
        for field in ('requirements', 'tests'):
            values = criterion.get(field)
            if (not isinstance(values, list) or not values
                    or any(not isinstance(value, str) or not value.strip() for value in values)):
                return False
        evidence = criterion.get('evidence', [])
        if not isinstance(evidence, list) or not evidence:
            return False
        for item in evidence:
            if not isinstance(item, dict) or item.get('result') != 'PASS':
                return False
            if not all(isinstance(item.get(field), str) and item[field].strip()
                       for field in ('procedure', 'environment', 'record')):
                return False
            if not is_current(item):
                return False
    return True


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--register', type=Path, default=REGISTER)
    args = parser.parse_args()
    data = json.loads(args.register.read_text())
    text = TICKETS.read_text()
    expected = inventory(text)
    actual = {item['id']: item['release'] for item in data['tickets']}
    if len(actual) != len(data['tickets']) or actual != expected:
        raise SystemExit(f'inventory mismatch: missing={sorted(expected.keys()-actual.keys())}, extra={sorted(actual.keys()-expected.keys())}, release differences={sorted(k for k in expected.keys() & actual.keys() if expected[k] != actual[k])}')
    hashes = scope_hashes(text)
    stale_scope = [item['id'] for item in data['tickets'] if item.get('scope_sha256') != hashes[item['id']]]
    if stale_scope:
        raise SystemExit(f'backlog scope changed; review and update register: {sorted(stale_scope)}')
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    dirty = bool(subprocess.check_output(['git', 'status', '--porcelain', '--untracked-files=normal'], cwd=ROOT, text=True).strip())
    print(f"Snapshot: {datetime.date.today().isoformat()}; HEAD {revision}; worktree {'dirty' if dirty else 'clean'}; baseline {data['snapshot_date']}")
    print(f"Backlog SHA-256: {hashlib.sha256(text.encode()).hexdigest()}")
    print(f"Denominator: {data['denominator_change']}")
    total = 0
    verified = []
    for release in ('V1', 'V2', 'V3'):
        rows = [item for item in data['tickets'] if item['release'] == release]
        done = [item['id'] for item in rows if complete(item)]
        total += len(rows)
        verified.extend(done)
        print(f'{release}: {len(done)}/{len(rows)} VERIFIED COMPLETE; {len(rows)-len(done)} OPEN')
        print('  Verified IDs: ' + (', '.join(done) if done else 'none'))
    print(f'Overall: {len(verified)}/{total} VERIFIED COMPLETE; {total-len(verified)} OPEN')
    reasons = collections.Counter(item.get('blocker', 'Evidence audit required') for item in data['tickets'] if not complete(item))
    print('Open evidence and blockers:')
    for reason, count in sorted(reasons.items()):
        print(f'  {count}: {reason}')
    if dirty:
        print('  Dirty worktree: evidence must cover unchanged affected paths; preserve the diff for snapshot reproducibility.')


if __name__ == '__main__':
    main()
