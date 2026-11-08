#!/usr/bin/env python3
"""Manage one-shot, user-selected macOS display captures. No service or network."""
import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import time
import uuid

ROOT = Path.home() / 'Library/Application Support/Script Kit Desktop Shots'
APP = Path.home() / 'Applications/Share Desktop Screenshot.app'


def status(rid):
    directory = ROOT / str(uuid.UUID(rid))
    receipt = directory / 'receipt.json'
    if not receipt.exists():
        return {'id': rid, 'status': 'no_receipt'}
    if directory.is_symlink() or receipt.is_symlink() or ROOT.is_symlink():
        raise ValueError('unexpected symlink')
    r = json.loads(receipt.read_bytes())
    if r['id'] != str(uuid.UUID(rid)) or r['schemaVersion'] != 1:
        raise ValueError('receipt identity mismatch')
    if r['status'] == 'awaiting_selection' and time.time() - receipt.stat().st_mtime > 315:
        r['status'] = 'stale_request'
    if r['status'] == 'captured':
        path = directory / 'desktop.png'
        if r['file'] != path.name or path.is_symlink() or path.stat().st_size != r['bytes']:
            raise ValueError('capture is missing or changed')
        with path.open('rb') as f:
            header = f.read(24)
        if header[:8] != b'\x89PNG\r\n\x1a\n' or header[12:16] != b'IHDR' or struct.unpack('>II', header[16:]) != (r['width'], r['height']):
            raise ValueError('invalid captured PNG')
        r['path'] = str(path)
    return r


def main():
    p = argparse.ArgumentParser(description=__doc__)
    s = p.add_subparsers(dest='op', required=True)
    s.add_parser('request', help='ask the desktop user to share one display for one PNG')
    s.add_parser('list', help='list local receipts, newest first; never opens the picker')
    s.add_parser('status', help='inspect one request').add_argument('id', type=uuid.UUID)
    a = p.parse_args()
    if a.op == 'status':
        return status(str(a.id))
    if a.op == 'list':
        return [status(q.parent.name) for q in sorted(ROOT.glob('*/receipt.json'), key=lambda q: q.stat().st_mtime, reverse=True)]
    if (os.environ.get('CI') not in (None, '', '0', 'false') or os.environ.get('SCRIPT_KIT_NONINTERACTIVE') not in (None, '', '0') or os.environ.get('SCRIPT_KIT_ALLOW_SCREEN_CAPTURE') == '0'):
        raise ValueError('NONINTERACTIVE_SAFETY_REFUSED')
    if not APP.is_dir():
        raise ValueError('missing_app: run install.sh first')
    rid = str(uuid.uuid4())
    result = subprocess.run(['/usr/bin/open', '-n', '-a', str(APP), '--args', '--request', rid], capture_output=True, timeout=15)
    if result.returncode:
        return {'id': rid, 'status': 'launch_failed', 'code': result.returncode}
    for _ in range(30):
        r = status(rid)
        if r['status'] != 'no_receipt':
            return r
        time.sleep(.1)
    return {'id': rid, 'status': 'launch_requested_unconfirmed'}


if __name__ == '__main__':
    try:
        result = main()
        print(json.dumps(result))
        if isinstance(result, dict) and result.get('status') == 'launch_failed':
            sys.exit(1)
    except (ValueError, KeyError, OSError, subprocess.SubprocessError) as e:
        print(json.dumps({'status': 'error', 'error': str(e)}))
        sys.exit(2)
