import json
import re
import sys

symbols_path, inventory_path, exclusions_path, arch = sys.argv[1:]
inventory = set(open(inventory_path, encoding='utf-8-sig').read().splitlines())
exclusions = json.load(open(exclusions_path, encoding='utf-8-sig'))
for item in exclusions:
    if not item.get('source') or not re.fullmatch(r'[A-Za-z_][A-Za-z0-9_]*', item['symbol']):
        raise ValueError('Each exact exclusion requires its source attribution')
excluded = {item['symbol'] for item in exclusions}
exports = set()
for line in open(symbols_path, encoding='utf-8-sig'):
    match = re.fullmatch(r'\s*[0-9A-Fa-f]+ T (\S+)\s*', line)
    if match:
        symbol = match[1]
        exports.add(symbol[1:] if arch == 'win32' and symbol.startswith('_') else symbol)
missing = sorted(inventory - exports)
unregistered = sorted(exports - inventory - excluded)
for symbol in missing:
    print('registered export missing from object: ' + symbol)
for symbol in unregistered:
    print('unregistered export: ' + symbol)
if missing or unregistered:
    sys.exit(1)
print(f'PASS registration exports={len(exports)} registered={len(inventory)} exact_exclusions={len(excluded)}')
