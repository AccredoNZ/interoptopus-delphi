import argparse
import hashlib
import json
import pathlib
import re


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--map', required=True)
    parser.add_argument('--output', required=True)
    parser.add_argument('--report', required=True)
    parser.add_argument('--symbols', required=True)
    parser.add_argument('--renames')
    parser.add_argument('--source', action='append', default=[])
    args = parser.parse_args()
    defined = {line.split()[0] for line in pathlib.Path(args.symbols).read_text(encoding='utf-8-sig').splitlines() if line.split()}
    map_path = pathlib.Path(args.map)
    map_bytes = map_path.read_bytes()
    map_text = map_bytes.decode('utf-8-sig', errors='strict')
    publics = {}
    for line in map_text.splitlines():
        match = re.fullmatch(r'\s*(0001:[0-9A-Fa-f]+)\s+(\S+)\s*', line)
        if match:
            address, symbol = match.groups()
            publics.setdefault(symbol, set()).add(address)
    requests = []
    if args.renames and pathlib.Path(args.renames).exists():
        for line in pathlib.Path(args.renames).read_text().splitlines():
            original, renamed = line.split()
            requests.append((original, renamed, args.renames))
    for source_path in args.source:
        source = pathlib.Path(source_path)
        text = source.read_text(encoding='utf-8-sig')
        owner_match = re.search(r'(?im)^\s*(?:unit|program)\s+(\w+)\s*;', text)
        if not owner_match:
            continue
        owner = owner_match[1]
        declaration = re.compile(r'(?im)^\s*(?:function|procedure)\s+(&?[A-Za-z_][A-Za-z0-9_]*)(?:(?!\b(?:function|procedure)\b).)*?\bexternal\s+name\s+\x27([^\x27]+)\x27\s*;', re.S)
        for match in declaration.finditer(text):
            name, original = match.groups()
            name = name.lstrip('&')
            line_number = text.count('\n', 0, match.start()) + 1
            requests.append((original, owner + '.' + name, f'{source}:{line_number}'))
    aliases = {}
    evidence = []
    for original, observed, source in requests:
        if original not in defined:
            continue
        rows = [(name, addresses) for name, addresses in publics.items()
                if name.lower() == observed.lower() or name.endswith('...' + observed)]
        addresses = {address for _, values in rows for address in values}
        if not addresses:
            continue
        if len(addresses) != 1:
            raise ValueError(f'Non-unique observed map symbol {observed}: {sorted(addresses)}')
        address = next(iter(addresses))
        if original in aliases and aliases[original] != address:
            raise ValueError(f'Conflicting source-backed aliases for {original}')
        aliases[original] = address
        evidence.append({'original': original, 'observed': observed, 'address': address, 'source': source})
    lines = [f' {address}       {symbol}' for symbol, address in sorted(aliases.items())]
    result = map_text + '\nSource-backed original COFF aliases\n' + '\n'.join(lines) + '\n'
    pathlib.Path(args.output).write_text(result, encoding='utf-8')
    report = {'source_map': str(map_path), 'source_map_sha256': hashlib.sha256(map_bytes).hexdigest(), 'aliases': evidence}
    pathlib.Path(args.report).write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(f'PASS observed map aliases={len(aliases)} original map SHA256={report["source_map_sha256"]}')


if __name__ == '__main__':
    main()
